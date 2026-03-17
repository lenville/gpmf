//! GPMF navigation: Validate, Next, FindNext, FindPrev, SeekToSamples.
//!
//! Corresponds to the navigation functions in `GPMF_parser.c`.

use crate::stream::GpmfStream;
use crate::types::*;

// ─── Internal helpers ────────────────────────────────────────────────────────

fn is_valid_size(ms: &GpmfStream<'_>, size: u32) -> bool {
    let nestsize = if ms.nest_size[ms.nest_level as usize] == 0 && ms.nest_level == 0 {
        ms.buffer_size_longs
    } else {
        ms.nest_size[ms.nest_level as usize]
    };
    size + 2 <= nestsize
}

fn skip_level(ms: &mut GpmfStream<'_>) -> Result<(), GpmfError> {
    let lvl = ms.nest_level as usize;
    ms.pos += ms.nest_size[lvl];
    ms.nest_size[lvl] = 0;

    while ms.nest_level > 0 && ms.nest_size[ms.nest_level as usize] == 0 {
        ms.nest_level -= 1;
    }

    if ms.pos + 1 >= ms.buffer_size_longs {
        return Err(GpmfError::BadStructure);
    }

    let size = data_size(ms.buffer[ms.pos as usize + 1]) >> 2;
    if !is_valid_size(ms, size) {
        Err(GpmfError::BadStructure)
    } else {
        Ok(())
    }
}

// ─── Public API ──────────────────────────────────────────────────────────────

impl<'a> GpmfStream<'a> {
    /// Validate that the GPMF structure is well-formed.
    ///
    /// Equivalent to `GPMF_Validate`.
    pub fn validate(&mut self, recurse: Levels) -> Result<(), GpmfError> {
        let mut ret: Result<(), GpmfError> = Ok(());
        let currpos = self.pos;
        let mut nestsize = self.nest_size[self.nest_level as usize];
        if nestsize == 0 && self.nest_level == 0 {
            nestsize = self.buffer_size_longs;
        }

        while self.pos + 1 < self.buffer_size_longs && nestsize > 0 {
            let key = self.buffer[self.pos as usize];

            if self.nest_level == 0 && key != keys::DEVICE && self.device_count == 0 && self.pos == 0 {
                return Err(GpmfError::BadStructure);
            }

            if is_valid_fourcc(key) {
                let type_size_repeat = self.buffer[self.pos as usize + 1];
                let size = data_size(type_size_repeat) >> 2;
                let type_raw = sample_type_raw(type_size_repeat);
                let st = SampleType::from_u8(type_raw);

                if st != SampleType::Nest
                    && st != SampleType::Complex
                    && st != SampleType::Compressed
                    && st.size_of() == 0
                {
                    ret = Err(GpmfError::UnknownType);
                    // continue looking for structural errors
                }

                if sample_size(type_size_repeat) == 0 {
                    return Err(GpmfError::BadStructure);
                }

                if size + 2 > nestsize {
                    return Err(GpmfError::BadStructure);
                }

                if st == SampleType::Nest && recurse.contains(Levels::RECURSE) {
                    self.pos += 2;
                    self.nest_level += 1;
                    if self.nest_level as usize > NEST_LIMIT {
                        return Err(GpmfError::BadStructure);
                    }
                    self.nest_size[self.nest_level as usize] = size;

                    let validnest = self.validate(recurse);
                    self.nest_level -= 1;

                    if let Err(GpmfError::BadStructure) = validnest {
                        return Err(GpmfError::BadStructure);
                    }
                    if let Err(GpmfError::UnknownType) = validnest {
                        ret = Err(GpmfError::UnknownType);
                    }

                    if self.nest_level == 0 {
                        self.device_count += 1;
                    }

                    self.pos += size;
                    nestsize -= 2 + size;

                    while (self.pos as usize) < self.buffer.len()
                        && nestsize > 0
                        && self.buffer[self.pos as usize] == keys::END
                    {
                        self.pos += 1;
                        nestsize -= 1;
                    }
                } else {
                    self.pos += 2 + size;
                    nestsize -= 2 + size;
                }

                if self.pos == self.buffer_size_longs {
                    self.pos = currpos;
                    return ret;
                }
            } else if key == keys::END {
                loop {
                    self.pos += 1;
                    nestsize -= 1;
                    if self.pos >= self.buffer_size_longs || nestsize == 0 || self.buffer[self.pos as usize] != 0 {
                        break;
                    }
                }
            } else if self.nest_level == 0 && self.device_count > 0 {
                self.pos = currpos;
                return ret;
            } else {
                return Err(GpmfError::BadStructure);
            }
        }

        self.pos = currpos;
        ret
    }

    /// Step to the next GPMF KLV entry.
    ///
    /// If `recurse` includes `RECURSE`, will descend into nested structures.
    /// Equivalent to `GPMF_Next`.
    pub fn next(&mut self, recurse: Levels) -> Result<(), GpmfError> {
        if self.pos + 1 >= self.buffer_size_longs {
            return Err(GpmfError::BufferEnd);
        }

        let type_raw = sample_type_raw(self.buffer[self.pos as usize + 1]);
        let st = SampleType::from_u8(type_raw);
        let size = data_size(self.buffer[self.pos as usize + 1]) >> 2;

        if !is_valid_size(self, size) {
            if recurse.contains(Levels::TOLERANT) && recurse.contains(Levels::RECURSE) {
                return skip_level(self);
            } else {
                return Err(GpmfError::BadStructure);
            }
        }

        if st == SampleType::Nest && self.buffer[self.pos as usize] == keys::DEVICE && self.nest_level == 0 {
            let lvl = self.nest_level as usize;
            self.last_level_pos[lvl] = self.pos;
            self.nest_size[lvl] = size;
            if recurse.contains(Levels::RECURSE) {
                self.pos += 2;
            } else {
                self.pos += 2 + size;
            }
        } else {
            if size + 2 > self.nest_size[self.nest_level as usize] {
                return Err(GpmfError::BadStructure);
            }

            if recurse.contains(Levels::RECURSE) && st == SampleType::Nest {
                let lvl = self.nest_level as usize;
                self.last_level_pos[lvl] = self.pos;
                self.pos += 2;
                self.nest_size[lvl] -= size + 2;

                self.nest_level += 1;
                if self.nest_level as usize > NEST_LIMIT {
                    return Err(GpmfError::BadStructure);
                }
                self.nest_size[self.nest_level as usize] = size;
            } else if recurse.contains(Levels::RECURSE) {
                self.pos += size + 2;
                self.nest_size[self.nest_level as usize] -= size + 2;
            } else {
                let lvl = self.nest_level as usize;
                if self.nest_size[lvl] - (size + 2) > 0 {
                    self.pos += size + 2;
                    self.nest_size[lvl] -= size + 2;
                } else {
                    return Err(GpmfError::Last);
                }
            }
        }

        // Skip padding / END markers
        while (self.pos as usize) < self.buffer.len()
            && self.nest_size[self.nest_level as usize] > 0
            && self.buffer[self.pos as usize] == keys::END
        {
            self.pos += 1;
            self.nest_size[self.nest_level as usize] -= 1;
        }

        // Pop exhausted nest levels
        while self.nest_level > 0 && self.nest_size[self.nest_level as usize] == 0 {
            self.nest_level -= 1;
        }

        if self.pos >= self.buffer_size_longs {
            return Err(GpmfError::BufferEnd);
        }

        // More END skipping
        while self.pos + 1 < self.buffer_size_longs
            && self.nest_size[self.nest_level as usize] > 0
            && self.buffer[self.pos as usize] == keys::END
        {
            self.pos += 1;
            self.nest_size[self.nest_level as usize] -= 1;
        }

        if self.pos + 1 >= self.buffer_size_longs {
            return Err(GpmfError::BufferEnd);
        }

        let key = self.buffer[self.pos as usize];
        if !is_valid_fourcc(key) {
            if recurse.contains(Levels::TOLERANT) && recurse.contains(Levels::RECURSE) {
                return skip_level(self);
            } else {
                return Err(GpmfError::BadStructure);
            }
        }

        if sample_size(self.buffer[self.pos as usize + 1]) == 0 {
            if recurse.contains(Levels::TOLERANT) && recurse.contains(Levels::RECURSE) {
                return skip_level(self);
            } else {
                return Err(GpmfError::BadStructure);
            }
        }

        let type_raw2 = sample_type_raw(self.buffer[self.pos as usize + 1]);
        let st2 = SampleType::from_u8(type_raw2);
        if st2 != SampleType::Nest
            && st2 != SampleType::Complex
            && st2 != SampleType::Compressed
            && st2.size_of() == 0
        {
            if recurse.contains(Levels::TOLERANT) {
                return self.next(recurse);
            } else {
                return Err(GpmfError::UnknownType);
            }
        }

        // Track device ID and name automatically
        if key == keys::DEVICE_ID && (self.pos as usize) + 2 < self.buffer.len() {
            self.device_id = u32::from_be(self.buffer[self.pos as usize + 2]);
        }
        if key == keys::DEVICE_NAME {
            if self.pos + 1 >= self.buffer_size_longs {
                return Err(GpmfError::BadStructure);
            }
            let dsize = data_packed_size(self.buffer[self.pos as usize + 1]) as usize;
            let copy_len = dsize.min(self.device_name.len() - 1);
            if (self.pos as usize) + 1 + ((dsize + 3) >> 2) >= self.buffer.len() {
                return Err(GpmfError::BadStructure);
            }
            let src = unsafe {
                std::slice::from_raw_parts(
                    self.buffer[self.pos as usize + 2..].as_ptr() as *const u8,
                    copy_len,
                )
            };
            self.device_name[..copy_len].copy_from_slice(src);
            self.device_name[copy_len] = 0;
        }

        let size2 = data_size(self.buffer[self.pos as usize + 1]) >> 2;
        if !is_valid_size(self, size2) {
            if recurse.contains(Levels::TOLERANT) && recurse.contains(Levels::RECURSE) {
                return skip_level(self);
            } else {
                return Err(GpmfError::BadStructure);
            }
        }

        Ok(())
    }

    /// Find the next KLV entry matching `fourcc`.
    ///
    /// On failure, the stream position is restored. Equivalent to `GPMF_FindNext`.
    pub fn find_next(&mut self, fourcc: u32, recurse: Levels) -> Result<(), GpmfError> {
        let prevstate = self.clone();

        if self.pos >= self.buffer_size_longs {
            return Err(GpmfError::BufferEnd);
        }

        loop {
            match self.next(recurse) {
                Ok(()) => {
                    if self.buffer[self.pos as usize] == fourcc {
                        return Ok(());
                    }
                }
                Err(e) => {
                    *self = prevstate;
                    return Err(e);
                }
            }
        }
    }

    /// Find a previous KLV entry matching `fourcc`.
    ///
    /// Searches backward from the current position. On failure, the position is restored.
    /// Equivalent to `GPMF_FindPrev`.
    pub fn find_prev(&mut self, fourcc: u32, recurse: Levels) -> Result<(), GpmfError> {
        let prevstate = self.clone();

        if self.pos >= self.buffer_size_longs || self.nest_level == 0 {
            *self = prevstate;
            return Err(GpmfError::BufferEnd);
        }

        let mut curr_level = self.nest_level;

        loop {
            self.last_seek[curr_level as usize] = self.pos;
            self.pos = self.last_level_pos[curr_level as usize - 1] + 2;
            self.nest_size[curr_level as usize] +=
                self.last_seek[curr_level as usize] - self.pos;

            loop {
                if self.last_seek[curr_level as usize] > self.pos
                    && self.buffer[self.pos as usize] == fourcc
                {
                    return Ok(());
                }
                let tol_flag = recurse & Levels::TOLERANT;
                if self.last_seek[curr_level as usize] <= self.pos
                    || self.next(Levels::CURRENT | tol_flag).is_err()
                {
                    break;
                }
            }

            curr_level -= 1;
            if !(recurse.contains(Levels::RECURSE) && curr_level > 0) {
                break;
            }
        }

        *self = prevstate;
        Err(GpmfError::Find)
    }

    /// Seek to the last data entry within the current stream.
    ///
    /// Equivalent to `GPMF_SeekToSamples`.
    pub fn seek_to_samples(&mut self) -> Result<(), GpmfError> {
        let prevstate = self.clone();

        if self.pos + 1 >= self.buffer_size_longs {
            return Err(GpmfError::BufferEnd);
        }

        let type_raw = sample_type_raw(self.buffer[self.pos as usize + 1]);
        let st = SampleType::from_u8(type_raw);

        if st == SampleType::Nest {
            if let Err(e) = self.next(Levels::RECURSE | Levels::TOLERANT) {
                *self = prevstate;
                return Err(e);
            }
        }

        let recurse = Levels::CURRENT | Levels::TOLERANT;
        loop {
            match self.next(recurse) {
                Ok(()) => {
                    if self.pos + 1 >= self.buffer_size_longs {
                        *self = prevstate;
                        return Err(GpmfError::BadStructure);
                    }

                    let size = data_size(self.buffer[self.pos as usize + 1]) >> 2;
                    if !is_valid_size(self, size) {
                        *self = prevstate;
                        return Err(GpmfError::BadStructure);
                    }

                    let type_raw = sample_type_raw(self.buffer[self.pos as usize + 1]);
                    let st = SampleType::from_u8(type_raw);

                    if st == SampleType::Nest {
                        return Ok(());
                    }

                    let lvl = self.nest_level as usize;
                    if size + 2 == self.nest_size[lvl] {
                        let key = self.key();
                        if keys::is_reserved(key) {
                            *self = prevstate;
                            return Err(GpmfError::Find);
                        }
                        return Ok(());
                    }

                    if self.pos + size + 2 >= self.buffer_size_longs {
                        *self = prevstate;
                        return Err(GpmfError::BadStructure);
                    }

                    if self.buffer[self.pos as usize]
                        == self.buffer[(self.pos + size + 2) as usize]
                    {
                        return Ok(());
                    }
                }
                Err(e) => {
                    *self = prevstate;
                    return Err(e);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::make_id;
    use crate::stream::make_devc_buffer;

    /// Build a DEVC buffer with a STRM containing DVID, STNM, and ACCL data.
    fn make_gyro_buffer() -> Vec<u32> {
        // DVID: type='L', size=4, repeat=1, value=1
        let dvid_tsr = make_type_size_count(SampleType::UnsignedLong, 4, 1);
        let dvid = [keys::DEVICE_ID, dvid_tsr, 1u32.to_be()];

        // STNM: type='c', size=4, repeat=1, value="Gyro"
        let stnm_tsr = make_type_size_count(SampleType::StringAscii, 4, 1);
        let stnm_val = u32::from_be_bytes(*b"Gyro");
        let stnm = [keys::STREAM_NAME, stnm_tsr, stnm_val];

        // SCAL: type='l', size=4, repeat=1, value=100 (big-endian)
        let scal_tsr = make_type_size_count(SampleType::SignedLong, 4, 1);
        let scal = [keys::SCALE, scal_tsr, 100u32.to_be()];

        // GYRO: type='s', size=6, repeat=2  (3-axis * 2 samples = 6 shorts = 12 bytes, but size=6 means struct_size=6)
        let gyro_key = make_id!(b'G', b'Y', b'R', b'O');
        let gyro_tsr = make_type_size_count(SampleType::SignedShort, 6, 2);
        // 6*2 = 12 bytes = 3 longs
        let gyro_data: [u32; 3] = [
            // x=100, y=200 as big-endian shorts packed into u32
            ((100u16 as u32) << 16) | (200u16 as u32),
            // z=300, x2=400
            ((300u16 as u32) << 16) | (400u16 as u32),
            // y2=500, z2=600
            ((500u16 as u32) << 16) | (600u16 as u32),
        ];

        // STRM nesting these 4 KLVs
        let strm_inner_words = dvid.len() + stnm.len() + scal.len() + 2 + gyro_data.len();
        let strm_tsr = make_type_size_count(SampleType::Nest, 4, strm_inner_words as u32);
        let mut strm = vec![keys::STREAM, strm_tsr];
        strm.extend_from_slice(&dvid);
        strm.extend_from_slice(&stnm);
        strm.extend_from_slice(&scal);
        strm.push(gyro_key);
        strm.push(gyro_tsr);
        strm.extend_from_slice(&gyro_data);

        make_devc_buffer(&strm)
    }

    #[test]
    fn test_validate_valid() {
        let buf = make_gyro_buffer();
        let mut stream = GpmfStream::new(&buf).unwrap();
        assert!(stream.validate(Levels::RECURSE).is_ok());
    }

    #[test]
    fn test_next_recurse_descends() {
        let buf = make_gyro_buffer();
        let mut stream = GpmfStream::new(&buf).unwrap();

        // First Next (recurse) should enter DEVC
        assert!(stream.next(Levels::RECURSE).is_ok());
        // Now we should be at STRM
        assert_eq!(stream.key(), keys::STREAM);

        // Next should enter STRM → DVID
        assert!(stream.next(Levels::RECURSE).is_ok());
        assert_eq!(stream.key(), keys::DEVICE_ID);
    }

    #[test]
    fn test_find_next() {
        let buf = make_gyro_buffer();
        let mut stream = GpmfStream::new(&buf).unwrap();

        let gyro_key = make_id!(b'G', b'Y', b'R', b'O');
        assert!(stream.find_next(gyro_key, Levels::RECURSE).is_ok());
        assert_eq!(stream.key(), gyro_key);
    }

    #[test]
    fn test_find_next_not_found() {
        let buf = make_gyro_buffer();
        let mut stream = GpmfStream::new(&buf).unwrap();

        let unknown_key = make_id!(b'X', b'X', b'X', b'X');
        let saved_pos = stream.pos;
        assert!(stream.find_next(unknown_key, Levels::RECURSE).is_err());
        assert_eq!(stream.pos, saved_pos); // position should be restored
    }

    #[test]
    fn test_find_prev() {
        let buf = make_gyro_buffer();
        let mut stream = GpmfStream::new(&buf).unwrap();

        let gyro_key = make_id!(b'G', b'Y', b'R', b'O');
        // Navigate to GYRO first
        assert!(stream.find_next(gyro_key, Levels::RECURSE).is_ok());
        // Now find SCAL going backward
        assert!(stream
            .find_prev(keys::SCALE, Levels::CURRENT)
            .is_ok());
        assert_eq!(stream.key(), keys::SCALE);
    }
}
