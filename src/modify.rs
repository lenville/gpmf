//! In-place modification of GPMF KLV entries.
//!
//! Corresponds to `GPMF_Modify` in the C library. Requires a mutable buffer.

use crate::stream::GpmfStreamMut;
use crate::types::*;

/// Byte-swap data from native endian into big-endian for writing into the GPMF buffer.
fn byteswap_to_be(input: &[u8], output: &mut [u8], sample_type: SampleType, struct_size: u32, repeat: u32) {
    let endian_size = sample_type.endian_size();
    let total_bytes = (struct_size * repeat) as usize;
    let copy_len = total_bytes.min(input.len()).min(output.len());

    if endian_size == 8 {
        // 64-bit swap
        let u32_count = (copy_len + 3) / 4;
        for i in (0..u32_count).step_by(2) {
            if i + 1 < u32_count {
                let off1 = i * 4;
                let off2 = (i + 1) * 4;
                if off1 + 4 <= input.len() && off2 + 4 <= input.len()
                    && off1 + 4 <= output.len() && off2 + 4 <= output.len()
                {
                    let v1 = u32::from_ne_bytes([input[off1], input[off1 + 1], input[off1 + 2], input[off1 + 3]]);
                    let v2 = u32::from_ne_bytes([input[off2], input[off2 + 1], input[off2 + 2], input[off2 + 3]]);
                    output[off1..off1 + 4].copy_from_slice(&v2.swap_bytes().to_ne_bytes());
                    output[off2..off2 + 4].copy_from_slice(&v1.swap_bytes().to_ne_bytes());
                }
            }
        }
    } else if endian_size >= 1 {
        match endian_size {
            2 => {
                for i in (0..copy_len).step_by(2) {
                    if i + 2 <= copy_len {
                        let v = u16::from_ne_bytes([input[i], input[i + 1]]);
                        output[i..i + 2].copy_from_slice(&v.to_be_bytes());
                    }
                }
            }
            4 => {
                for i in (0..copy_len).step_by(4) {
                    if i + 4 <= copy_len {
                        let v = u32::from_ne_bytes([input[i], input[i + 1], input[i + 2], input[i + 3]]);
                        output[i..i + 4].copy_from_slice(&v.to_be_bytes());
                    }
                }
            }
            _ => {
                // 1-byte, no swap needed
                output[..copy_len].copy_from_slice(&input[..copy_len]);
            }
        }
    }
}

impl<'a> GpmfStreamMut<'a> {
    /// Find and in-place overwrite a GPMF KLV with new KLV, if the aligned lengths match.
    ///
    /// Equivalent to `GPMF_Modify`.
    pub fn modify(
        &mut self,
        orig_fourcc: u32,
        new_fourcc: u32,
        new_type: SampleType,
        new_struct_size: u32,
        new_repeat: u32,
        new_data: &[u8],
    ) -> Result<(), GpmfError> {
        let new_data_size_longs = (new_struct_size * new_repeat + 3) >> 2;
        let pos = self.pos as usize;

        if pos + 1 + new_data_size_longs as usize >= self.buffer_size_longs as usize {
            return Err(GpmfError::BadStructure);
        }

        // Create a read-only view for searching
        let ref_stream = self.as_ref_stream();

        // Check current position first
        let key = self.buffer[pos];
        let tsr = self.buffer[pos + 1];
        let ssize = sample_size(tsr);
        let repeat_val = sample_repeat(tsr);

        if key == orig_fourcc && ((ssize * repeat_val + 3) >> 2) == ((new_struct_size * new_repeat + 3) >> 2)
        {
            self.buffer[pos] = new_fourcc;
            self.buffer[pos + 1] = make_type_size_count(new_type, new_struct_size, new_repeat);

            let data_offset = (pos + 2) * 4;
            let buf_bytes = unsafe {
                std::slice::from_raw_parts_mut(
                    self.buffer.as_mut_ptr() as *mut u8,
                    self.buffer.len() * 4,
                )
            };
            let copy_len = (new_struct_size * new_repeat) as usize;
            byteswap_to_be(new_data, &mut buf_bytes[data_offset..data_offset + copy_len], new_type, new_struct_size, new_repeat);
            return Ok(());
        }

        // Search forward
        let mut fs = ref_stream.clone();
        if fs.find_next(orig_fourcc, Levels::CURRENT | Levels::TOLERANT).is_ok() {
            let fpos = fs.pos as usize;
            let ftsr = self.buffer[fpos + 1];
            let fssize = sample_size(ftsr);
            let frepeat = sample_repeat(ftsr);
            if ((fssize * frepeat + 3) >> 2) == ((new_struct_size * new_repeat + 3) >> 2) {
                self.buffer[fpos] = new_fourcc;
                self.buffer[fpos + 1] = make_type_size_count(new_type, new_struct_size, new_repeat);
                let data_offset = (fpos + 2) * 4;
                let buf_bytes = unsafe {
                    std::slice::from_raw_parts_mut(
                        self.buffer.as_mut_ptr() as *mut u8,
                        self.buffer.len() * 4,
                    )
                };
                let copy_len = (new_struct_size * new_repeat) as usize;
                byteswap_to_be(new_data, &mut buf_bytes[data_offset..data_offset + copy_len], new_type, new_struct_size, new_repeat);
                return Ok(());
            }
            return Err(GpmfError::BadStructure);
        }

        // Search backward
        let mut fs = ref_stream.clone();
        if fs.find_prev(orig_fourcc, Levels::CURRENT | Levels::TOLERANT).is_ok() {
            let fpos = fs.pos as usize;
            let ftsr = self.buffer[fpos + 1];
            let fssize = sample_size(ftsr);
            let frepeat = sample_repeat(ftsr);
            if ((fssize * frepeat + 3) >> 2) == ((new_struct_size * new_repeat + 3) >> 2) {
                self.buffer[fpos] = new_fourcc;
                self.buffer[fpos + 1] = make_type_size_count(new_type, new_struct_size, new_repeat);
                let data_offset = (fpos + 2) * 4;
                let buf_bytes = unsafe {
                    std::slice::from_raw_parts_mut(
                        self.buffer.as_mut_ptr() as *mut u8,
                        self.buffer.len() * 4,
                    )
                };
                let copy_len = (new_struct_size * new_repeat) as usize;
                byteswap_to_be(new_data, &mut buf_bytes[data_offset..data_offset + copy_len], new_type, new_struct_size, new_repeat);
                return Ok(());
            }
            return Err(GpmfError::BadStructure);
        }

        // Search from beginning
        let mut fs = ref_stream;
        fs.reset_state();
        if fs.find_next(orig_fourcc, Levels::RECURSE | Levels::TOLERANT).is_ok() {
            let fpos = fs.pos as usize;
            let ftsr = self.buffer[fpos + 1];
            let fssize = sample_size(ftsr);
            let frepeat = sample_repeat(ftsr);
            if ((fssize * frepeat + 3) >> 2) == ((new_struct_size * new_repeat + 3) >> 2) {
                self.buffer[fpos] = new_fourcc;
                self.buffer[fpos + 1] = make_type_size_count(new_type, new_struct_size, new_repeat);
                let data_offset = (fpos + 2) * 4;
                let buf_bytes = unsafe {
                    std::slice::from_raw_parts_mut(
                        self.buffer.as_mut_ptr() as *mut u8,
                        self.buffer.len() * 4,
                    )
                };
                let copy_len = (new_struct_size * new_repeat) as usize;
                byteswap_to_be(new_data, &mut buf_bytes[data_offset..data_offset + copy_len], new_type, new_struct_size, new_repeat);
                return Ok(());
            }
            return Err(GpmfError::BadStructure);
        }

        Err(GpmfError::Find)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stream::make_devc_buffer;

    #[test]
    fn test_modify_at_current_pos() {
        // Build a buffer with DVID inside DEVC
        let dvid_tsr = make_type_size_count(SampleType::UnsignedLong, 4, 1);
        let mut buf = make_devc_buffer(&[keys::DEVICE_ID, dvid_tsr, 1u32.to_be()]);

        let mut stream = GpmfStreamMut::new(&mut buf).unwrap();
        // Navigate into DEVC to DVID
        {
            let mut rs = stream.as_ref_stream();
            rs.next(Levels::RECURSE).unwrap(); // enter DEVC → DVID
            let new_pos = rs.pos;
            let new_nest_level = rs.nest_level;
            let new_nest_size = rs.nest_size;
            let new_last_level_pos = rs.last_level_pos;
            drop(rs);
            stream.pos = new_pos;
            stream.nest_level = new_nest_level;
            stream.nest_size = new_nest_size;
            stream.last_level_pos = new_last_level_pos;
        }

        // Modify DVID value to 42
        let new_val = 42u32.to_ne_bytes();
        stream
            .modify(keys::DEVICE_ID, keys::DEVICE_ID, SampleType::UnsignedLong, 4, 1, &new_val)
            .unwrap();

        // Verify the value was written as big-endian
        let written_pos = stream.pos as usize + 2;
        let written = u32::from_be(stream.buffer[written_pos]);
        assert_eq!(written, 42);
    }
}
