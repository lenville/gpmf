//! KLV accessor methods: Key, Type, StructSize, Repeat, RawData, NestLevel, etc.
//!
//! Corresponds to the "Get information" functions in `GPMF_parser.h`.

use crate::complex;
use crate::stream::GpmfStream;
use crate::types::*;

impl<'a> GpmfStream<'a> {
    /// Return the current FourCC key.
    #[inline]
    pub fn key(&self) -> u32 {
        self.buffer[self.pos as usize]
    }

    /// Return the type of the current KLV entry.
    ///
    /// For compressed entries, returns the inner (decompressed) type.
    pub fn sample_type(&self) -> SampleType {
        if self.pos + 1 >= self.buffer_size_longs {
            return SampleType::Error;
        }
        let st = SampleType::from_u8(sample_type_raw(self.buffer[self.pos as usize + 1]));
        if st == SampleType::Compressed && self.pos + 2 < self.buffer_size_longs {
            SampleType::from_u8(sample_type_raw(self.buffer[self.pos as usize + 2]))
        } else {
            st
        }
    }

    /// Return the struct size (in bytes) of the current KLV entry.
    pub fn struct_size(&self) -> u32 {
        if self.pos + 1 >= self.buffer_size_longs {
            return 0;
        }
        let tsr = self.buffer[self.pos as usize + 1];
        let st = SampleType::from_u8(sample_type_raw(tsr));
        if st == SampleType::Compressed && self.pos + 2 < self.buffer_size_longs {
            sample_size(self.buffer[self.pos as usize + 2])
        } else {
            sample_size(tsr)
        }
    }

    /// Return the repeat count (number of samples) of the current KLV entry.
    pub fn repeat(&self) -> u32 {
        if self.pos + 1 >= self.buffer_size_longs {
            return 0;
        }
        let tsr = self.buffer[self.pos as usize + 1];
        let st = SampleType::from_u8(sample_type_raw(tsr));
        if st == SampleType::Compressed && self.pos + 2 < self.buffer_size_longs {
            sample_repeat(self.buffer[self.pos as usize + 2])
        } else {
            sample_repeat(tsr)
        }
    }

    /// Return the number of elements within each sample structure.
    ///
    /// For example, 3-axis gyro data with struct_size=6 and type 's' (2 bytes) returns 3.
    pub fn elements_in_struct(&self) -> u32 {
        if self.pos + 1 >= self.buffer_size_longs {
            return 0;
        }
        let tsr = self.buffer[self.pos as usize + 1];
        let type_raw = sample_type_raw(tsr);
        let st = SampleType::from_u8(type_raw);
        let ssize = sample_size(tsr);

        if st != SampleType::Nest && st != SampleType::Complex && st != SampleType::Compressed {
            let tsize = st.size_of();
            if tsize > 0 { ssize / tsize } else { 0 }
        } else if st == SampleType::Complex {
            // Look backwards for TYPE
            let mut find_stream = self.clone();
            if find_stream
                .find_prev(keys::TYPE, Levels::CURRENT | Levels::TOLERANT)
                .is_ok()
            {
                let raw = find_stream.raw_data();
                let mut tmp = [0u8; 64];
                if let Ok(n) = complex::expand_complex_type(raw, &mut tmp) {
                    n as u32
                } else {
                    0
                }
            } else {
                0
            }
        } else if st == SampleType::Compressed && self.pos + 2 < self.buffer_size_longs {
            let inner_tsr = self.buffer[self.pos as usize + 2];
            let inner_type = SampleType::from_u8(sample_type_raw(inner_tsr));
            let inner_ssize = sample_size(inner_tsr);
            let tsize = inner_type.size_of();
            if tsize > 0 { inner_ssize / tsize } else { 0 }
        } else {
            0
        }
    }

    /// Return the packed (unaligned) raw data size in bytes.
    pub fn raw_data_size(&self) -> u32 {
        if self.pos + 1 >= self.buffer_size_longs {
            return 0;
        }
        let tsr = self.buffer[self.pos as usize + 1];
        let size = data_packed_size(tsr);
        if size >> 2 > 0 {
            // Validate size fits
            let size_longs = data_size(tsr) >> 2;
            if self.pos + 2 + size_longs > self.buffer_size_longs {
                return 0;
            }
        }
        size
    }

    /// Return a byte slice to the raw KLV data payload.
    pub fn raw_data(&self) -> &[u8] {
        let packed = self.raw_data_size() as usize;
        if packed == 0 {
            return &[];
        }
        let start = (self.pos as usize + 2) * 4;
        let end = start + packed;
        let all_bytes = unsafe {
            std::slice::from_raw_parts(self.buffer.as_ptr() as *const u8, self.buffer.len() * 4)
        };
        if end <= all_bytes.len() {
            &all_bytes[start..end]
        } else {
            &[]
        }
    }

    /// Return the formatted (uncompressed) data size in bytes.
    pub fn formatted_data_size(&self) -> u32 {
        if self.pos + 1 >= self.buffer_size_longs {
            return 0;
        }
        let tsr = self.buffer[self.pos as usize + 1];
        let st = SampleType::from_u8(sample_type_raw(tsr));
        let size = sample_size(tsr) * sample_repeat(tsr);
        if st == SampleType::Compressed && self.pos + 2 < self.buffer_size_longs {
            let inner = self.buffer[self.pos as usize + 2];
            sample_size(inner) * sample_repeat(inner)
        } else {
            size
        }
    }

    /// Return the scaled data size for the given output type.
    pub fn scaled_data_size(&self, output_type: SampleType) -> u32 {
        if self.pos + 1 >= self.buffer_size_longs {
            return 0;
        }
        let elements = self.elements_in_struct();
        let samples = self.repeat();
        output_type.size_of() * elements * samples
    }

    /// Return the number of samples, accounting for multi-sample (repeated FourCC) entries.
    pub fn payload_sample_count(&self) -> u32 {
        let fourcc = self.key();
        let mut find_stream = self.clone();
        if find_stream
            .find_next(fourcc, Levels::CURRENT | Levels::TOLERANT)
            .is_ok()
        {
            let mut count = 2u32;
            while find_stream
                .find_next(fourcc, Levels::CURRENT | Levels::TOLERANT)
                .is_ok()
            {
                count += 1;
            }
            count
        } else {
            let r = self.repeat();
            if r == 0 { 1 } else { r }
        }
    }

    /// Return the current nest level.
    #[inline]
    pub fn nest_level(&self) -> u32 {
        self.nest_level
    }

    /// Return the current device ID.
    #[inline]
    pub fn device_id(&self) -> u32 {
        self.device_id
    }

    /// Return the current device name as a string slice.
    pub fn device_name(&self) -> &str {
        let len = self.device_name.iter().position(|&b| b == 0).unwrap_or(self.device_name.len());
        std::str::from_utf8(&self.device_name[..len]).unwrap_or("")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::make_id;
    use crate::stream::make_devc_buffer;

    fn make_simple_buffer() -> Vec<u32> {
        // STRM containing STNM + ACCL
        let stnm_tsr = make_type_size_count(SampleType::StringAscii, 8, 1);
        let stnm_val1 = u32::from_be_bytes(*b"Acce");
        let stnm_val2 = u32::from_be_bytes(*b"lero");
        let stnm = [keys::STREAM_NAME, stnm_tsr, stnm_val1, stnm_val2];

        let accl_key = make_id!(b'A', b'C', b'C', b'L');
        let accl_tsr = make_type_size_count(SampleType::SignedShort, 6, 1);
        // 6 bytes → 2 longs (padded)
        let accl_data: [u32; 2] = [
            ((100u16 as u32) << 16) | (200u16 as u32),
            ((300u16 as u32) << 16),
        ];

        let strm_inner_words = stnm.len() + 2 + accl_data.len();
        let strm_tsr = make_type_size_count(SampleType::Nest, 4, strm_inner_words as u32);
        let mut strm = vec![keys::STREAM, strm_tsr];
        strm.extend_from_slice(&stnm);
        strm.push(accl_key);
        strm.push(accl_tsr);
        strm.extend_from_slice(&accl_data);

        make_devc_buffer(&strm)
    }

    #[test]
    fn test_key_at_start() {
        let buf = make_simple_buffer();
        let stream = GpmfStream::new(&buf).unwrap();
        assert_eq!(stream.key(), keys::DEVICE);
    }

    #[test]
    fn test_navigate_and_type() {
        let buf = make_simple_buffer();
        let mut stream = GpmfStream::new(&buf).unwrap();
        let accl_key = make_id!(b'A', b'C', b'C', b'L');

        stream.find_next(accl_key, Levels::RECURSE).unwrap();
        assert_eq!(stream.sample_type(), SampleType::SignedShort);
        assert_eq!(stream.struct_size(), 6);
        assert_eq!(stream.repeat(), 1);
        assert_eq!(stream.elements_in_struct(), 3); // 6 bytes / 2 = 3 shorts
    }

    #[test]
    fn test_nest_level() {
        let buf = make_simple_buffer();
        let mut stream = GpmfStream::new(&buf).unwrap();

        assert_eq!(stream.nest_level(), 0);
        // Enter DEVC → level stays 0 but we're inside now
        stream.next(Levels::RECURSE).unwrap();
        // Now at STRM
        assert_eq!(stream.key(), keys::STREAM);
        // Enter STRM → we go deeper
        stream.next(Levels::RECURSE).unwrap();
        // Inside STRM, this is level 2
        assert!(stream.nest_level() >= 1);
    }

    #[test]
    fn test_raw_data() {
        let buf = make_simple_buffer();
        let mut stream = GpmfStream::new(&buf).unwrap();
        let accl_key = make_id!(b'A', b'C', b'C', b'L');
        stream.find_next(accl_key, Levels::RECURSE).unwrap();

        let raw = stream.raw_data();
        assert_eq!(raw.len(), 6); // 6 bytes
    }
}
