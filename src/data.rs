//! Data extraction: FormattedData and ScaledData.
//!
//! Corresponds to `GPMF_FormattedData` and `GPMF_ScaledData` in the C library.

use crate::complex;
use crate::stream::GpmfStream;
use crate::types::*;


/// Byte-swap a single element from big-endian source bytes into native-endian output bytes.
/// Returns the number of bytes consumed/written.
fn swap_element(src: &[u8], dst: &mut [u8], typesize: usize) -> usize {
    match typesize {
        2 => {
            if src.len() >= 2 && dst.len() >= 2 {
                let val = u16::from_be_bytes([src[0], src[1]]);
                dst[..2].copy_from_slice(&val.to_ne_bytes());
            }
            2
        }
        4 => {
            if src.len() >= 4 && dst.len() >= 4 {
                let val = u32::from_be_bytes([src[0], src[1], src[2], src[3]]);
                dst[..4].copy_from_slice(&val.to_ne_bytes());
            }
            4
        }
        8 => {
            if src.len() >= 8 && dst.len() >= 8 {
                let val = u64::from_be_bytes([
                    src[0], src[1], src[2], src[3], src[4], src[5], src[6], src[7],
                ]);
                dst[..8].copy_from_slice(&val.to_ne_bytes());
            }
            8
        }
        n => {
            // No swap (1-byte types, GUIDs, etc.)
            let copy_len = n.min(src.len()).min(dst.len());
            dst[..copy_len].copy_from_slice(&src[..copy_len]);
            n
        }
    }
}

// ─── FormattedData ───────────────────────────────────────────────────────────

impl<'a> GpmfStream<'a> {
    /// Extract samples from the current KLV entry into `output`, converting from
    /// big-endian to native endianness.
    ///
    /// Equivalent to `GPMF_FormattedData`.
    pub fn formatted_data(
        &self,
        output: &mut [u8],
        sample_offset: u32,
        read_samples: u32,
    ) -> Result<(), GpmfError> {
        if self.pos + 1 >= self.buffer_size_longs {
            return Err(GpmfError::Memory);
        }

        let tsr = self.buffer[self.pos as usize + 1];
        let st = SampleType::from_u8(sample_type_raw(tsr));
        let ssize = sample_size(tsr) as usize;
        let total_packed = data_packed_size(tsr) as usize;

        if st == SampleType::Nest {
            return Err(GpmfError::BadStructure);
        }

        // Get raw data pointer
        let all_bytes = unsafe {
            std::slice::from_raw_parts(
                self.buffer.as_ptr() as *const u8,
                self.buffer.len() * 4,
            )
        };
        let data_start = (self.pos as usize + 2) * 4;

        if st == SampleType::Compressed {
            // For compressed data we'd decompress first, but for now return unsupported
            return Err(GpmfError::TypeNotSupported);
        }

        if ssize * read_samples as usize > output.len() {
            return Err(GpmfError::Memory);
        }

        let skip = sample_offset as usize * ssize;
        if skip + ssize * read_samples as usize > total_packed {
            return Err(GpmfError::Memory);
        }

        let data = &all_bytes[data_start + skip..];

        // Determine type info for byte-swapping
        let (elements, type_sizes) = if st == SampleType::Complex {
            // Look up TYPE
            let mut find_stream = self.clone();
            if find_stream
                .find_prev(keys::TYPE, Levels::RECURSE | Levels::TOLERANT)
                .is_ok()
            {
                let type_data = find_stream.raw_data();
                let mut expanded = [0u8; 64];
                match complex::expand_complex_type(type_data, &mut expanded) {
                    Ok(n) => {
                        let computed_size = complex::size_of_complex_type(&expanded[..n]);
                        if computed_size as usize != ssize {
                            return Err(GpmfError::TypeNotSupported);
                        }
                        let sizes: Vec<usize> = (0..n)
                            .map(|i| {
                                let t = SampleType::from_u8(expanded[i]);
                                let es = t.endian_size();
                                if t == SampleType::FourCC {
                                    1 // don't swap FourCC
                                } else if es > 0 {
                                    es as usize
                                } else {
                                    t.size_of() as usize
                                }
                            })
                            .collect();
                        (n, sizes)
                    }
                    Err(_) => return Err(GpmfError::TypeNotSupported),
                }
            } else {
                return Err(GpmfError::TypeNotSupported);
            }
        } else {
            let typesize = if st == SampleType::FourCC {
                1usize // Don't byte-swap FourCC
            } else {
                let es = st.endian_size();
                if es <= 0 {
                    return Err(GpmfError::Memory);
                }
                es as usize
            };
            let n = ssize / typesize.max(1);
            let sizes = vec![typesize; n];
            (n, sizes)
        };

        let mut src_off = 0usize;
        let mut dst_off = 0usize;

        for _ in 0..read_samples {
            for i in 0..elements {
                let ts = type_sizes[i];
                if src_off + ts > data.len() || dst_off + ts > output.len() {
                    return Err(GpmfError::Memory);
                }
                swap_element(&data[src_off..], &mut output[dst_off..], ts);
                src_off += ts;
                dst_off += ts;
            }
        }

        Ok(())
    }

    /// Extract scaled data from the current KLV. Finds the SCAL entry in the same stream
    /// and divides each element by the corresponding scale value.
    ///
    /// Output always as `f64`.
    /// Equivalent to `GPMF_ScaledData` (simplified — always outputs doubles).
    pub fn scaled_data(
        &self,
        output: &mut [f64],
        sample_offset: u32,
        read_samples: u32,
    ) -> Result<(), GpmfError> {
        if self.pos + 1 >= self.buffer_size_longs {
            return Err(GpmfError::Memory);
        }

        let elements = self.elements_in_struct() as usize;
        let ssize = self.struct_size() as usize;
        let st = self.sample_type();

        if elements == 0 || ssize == 0 {
            return Err(GpmfError::BadStructure);
        }

        // Need elements * read_samples entries in output
        let needed = elements * read_samples as usize;
        if output.len() < needed {
            return Err(GpmfError::Memory);
        }

        // First extract formatted (byte-swapped) data
        let formatted_size = ssize * read_samples as usize;
        let mut formatted = vec![0u8; formatted_size];
        self.formatted_data(&mut formatted, sample_offset, read_samples)?;

        // Find SCAL
        let mut find_stream = self.clone();
        let (scale_values, scale_count) = if find_stream
            .find_prev(keys::SCALE, Levels::CURRENT | Levels::TOLERANT)
            .is_ok()
        {
            let scal_type = find_stream.sample_type();
            let scal_elements = find_stream.elements_in_struct() as usize;
            let scal_raw_size = find_stream.raw_data_size() as usize;
            let scal_ssize = find_stream.struct_size() as usize;

            // Extract SCAL formatted data
            let mut scal_formatted = vec![0u8; scal_raw_size.max(scal_ssize)];
            find_stream.formatted_data(&mut scal_formatted[..scal_ssize], 0, 1)?;

            // Convert scale values to f64
            let mut scales = Vec::with_capacity(scal_elements);
            for i in 0..scal_elements {
                let scale = read_value_as_f64(&scal_formatted, i, scal_type, scal_ssize / scal_elements);
                if scale == 0.0 {
                    scales.push(1.0); // avoid divide-by-zero
                } else {
                    scales.push(scale);
                }
            }
            (scales, scal_elements)
        } else {
            // No SCAL — use 1.0
            (vec![1.0f64; elements], elements)
        };

        // Convert data and apply scale
        let elem_size = ssize / elements;
        for s in 0..read_samples as usize {
            for e in 0..elements {
                let offset = s * ssize + e * elem_size;
                let _val = read_value_as_f64(&formatted, 0, st, elem_size);
                let scale_idx = if scale_count == 1 { 0 } else { e.min(scale_count - 1) };
                let raw_val = read_value_as_f64_at(&formatted, offset, st, elem_size);
                output[s * elements + e] = raw_val / scale_values[scale_idx];
            }
        }

        Ok(())
    }
}

/// Read a single value from formatted (native-endian) bytes at the given element index.
fn read_value_as_f64(data: &[u8], elem_idx: usize, st: SampleType, elem_size: usize) -> f64 {
    read_value_as_f64_at(data, elem_idx * elem_size, st, elem_size)
}

/// Read a single value from formatted (native-endian) bytes at a byte offset.
fn read_value_as_f64_at(data: &[u8], offset: usize, st: SampleType, _elem_size: usize) -> f64 {
    if offset >= data.len() {
        return 0.0;
    }
    let d = &data[offset..];
    match st {
        SampleType::SignedByte => {
            if d.is_empty() { return 0.0; }
            d[0] as i8 as f64
        }
        SampleType::UnsignedByte => {
            if d.is_empty() { return 0.0; }
            d[0] as f64
        }
        SampleType::SignedShort => {
            if d.len() < 2 { return 0.0; }
            i16::from_ne_bytes([d[0], d[1]]) as f64
        }
        SampleType::UnsignedShort => {
            if d.len() < 2 { return 0.0; }
            u16::from_ne_bytes([d[0], d[1]]) as f64
        }
        SampleType::Float => {
            if d.len() < 4 { return 0.0; }
            f32::from_ne_bytes([d[0], d[1], d[2], d[3]]) as f64
        }
        SampleType::SignedLong | SampleType::Q15_16FixedPoint => {
            if d.len() < 4 { return 0.0; }
            i32::from_ne_bytes([d[0], d[1], d[2], d[3]]) as f64
        }
        SampleType::UnsignedLong => {
            if d.len() < 4 { return 0.0; }
            u32::from_ne_bytes([d[0], d[1], d[2], d[3]]) as f64
        }
        SampleType::Double | SampleType::Q31_32FixedPoint => {
            if d.len() < 8 { return 0.0; }
            f64::from_ne_bytes([d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]])
        }
        SampleType::Signed64BitInt => {
            if d.len() < 8 { return 0.0; }
            i64::from_ne_bytes([d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]]) as f64
        }
        SampleType::Unsigned64BitInt => {
            if d.len() < 8 { return 0.0; }
            u64::from_ne_bytes([d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]]) as f64
        }
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::make_id;
    use crate::stream::make_devc_buffer;

    fn make_buffer_with_scal() -> Vec<u32> {
        // SCAL: type='f', size=4, repeat=1, value=100.0 (big-endian)
        let scal_tsr = make_type_size_count(SampleType::Float, 4, 1);
        let scal_val = 100.0f32.to_be_bytes();
        let scal_u32 = u32::from_ne_bytes(scal_val);

        // ACCL: type='f', size=12, repeat=1 (3-axis, one sample)
        let accl_key = make_id!(b'A', b'C', b'C', b'L');
        let accl_tsr = make_type_size_count(SampleType::Float, 12, 1);
        let ax = 980.0f32.to_be_bytes();
        let ay = 0.0f32.to_be_bytes();
        let az = 10.0f32.to_be_bytes();

        let strm_inner: Vec<u32> = vec![
            keys::SCALE,
            scal_tsr,
            scal_u32,
            accl_key,
            accl_tsr,
            u32::from_ne_bytes(ax),
            u32::from_ne_bytes(ay),
            u32::from_ne_bytes(az),
        ];
        let strm_tsr = make_type_size_count(SampleType::Nest, 4, strm_inner.len() as u32);
        let mut strm = vec![keys::STREAM, strm_tsr];
        strm.extend_from_slice(&strm_inner);

        make_devc_buffer(&strm)
    }

    #[test]
    fn test_formatted_data() {
        let buf = make_buffer_with_scal();
        let mut stream = GpmfStream::new(&buf).unwrap();
        let accl_key = make_id!(b'A', b'C', b'C', b'L');
        stream.find_next(accl_key, Levels::RECURSE).unwrap();

        let mut out = [0u8; 12];
        stream.formatted_data(&mut out, 0, 1).unwrap();

        // Should have native-endian floats
        let x = f32::from_ne_bytes([out[0], out[1], out[2], out[3]]);
        let y = f32::from_ne_bytes([out[4], out[5], out[6], out[7]]);
        let z = f32::from_ne_bytes([out[8], out[9], out[10], out[11]]);

        assert!((x - 980.0).abs() < 0.01);
        assert!((y - 0.0).abs() < 0.01);
        assert!((z - 10.0).abs() < 0.01);
    }

    #[test]
    fn test_scaled_data() {
        let buf = make_buffer_with_scal();
        let mut stream = GpmfStream::new(&buf).unwrap();
        let accl_key = make_id!(b'A', b'C', b'C', b'L');
        stream.find_next(accl_key, Levels::RECURSE).unwrap();

        let mut out = [0.0f64; 3];
        stream.scaled_data(&mut out, 0, 1).unwrap();

        assert!((out[0] - 9.8).abs() < 0.01);
        assert!((out[1] - 0.0).abs() < 0.01);
        assert!((out[2] - 0.1).abs() < 0.01);
    }
}
