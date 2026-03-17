//! GPMF stream state struct and initialization.
//!
//! Corresponds to the `GPMF_stream` struct and `GPMF_Init` / `GPMF_ResetState` / `GPMF_CopyState`
//! functions in the C library.

use crate::types::*;

/// The core GPMF stream-parsing state.
///
/// Holds a reference to a `&[u32]` buffer and all cursor / nesting state needed to
/// navigate through the KLV hierarchy.
#[derive(Clone, Debug)]
pub struct GpmfStream<'a> {
    /// The raw GPMF buffer (big-endian u32 words).
    pub(crate) buffer: &'a [u32],
    /// Effective length of the buffer we scan (in u32 words). May be <= buffer.len().
    pub(crate) buffer_size_longs: u32,
    /// Current read position (in u32 words).
    pub(crate) pos: u32,
    /// Per-level: position where we entered the current (or parent) nest.
    pub(crate) last_level_pos: [u32; NEST_LIMIT],
    /// Per-level: remaining size (in u32 words) of the current nest.
    pub(crate) nest_size: [u32; NEST_LIMIT],
    /// Per-level: last seek position (used by FindPrev).
    pub(crate) last_seek: [u32; NEST_LIMIT],
    /// Current nesting depth (0 = top level).
    pub(crate) nest_level: u32,
    /// Number of DEVC blocks seen so far.
    pub(crate) device_count: u32,
    /// Current device ID (from DVID).
    pub(crate) device_id: u32,
    /// Current device name (from DVNM), null-terminated ASCII.
    pub(crate) device_name: [u8; 32],
}

impl<'a> GpmfStream<'a> {
    /// Initialize a new GPMF stream from a `u32` buffer.
    ///
    /// This is the equivalent of `GPMF_Init` in the C library. The buffer must start
    /// with one or more `DEVC` (device) KLV entries. The effective scan length is
    /// computed from the sum of all leading DEVC entries.
    pub fn new(buffer: &'a [u32]) -> Result<Self, GpmfError> {
        if buffer.is_empty() {
            return Err(GpmfError::Memory);
        }

        // Walk leading DEVC entries to determine the effective buffer size.
        let mut pos: usize = 0;
        while pos + 1 < buffer.len() && buffer[pos] == keys::DEVICE {
            let size = data_size(buffer[pos + 1]) >> 2; // size in longs
            pos += 2 + size as usize;
        }

        if pos == 0 || pos > buffer.len() {
            return Err(GpmfError::BadStructure);
        }

        let mut stream = GpmfStream {
            buffer,
            buffer_size_longs: pos as u32,
            pos: 0,
            last_level_pos: [0; NEST_LIMIT],
            nest_size: [0; NEST_LIMIT],
            last_seek: [0; NEST_LIMIT],
            nest_level: 0,
            device_count: 0,
            device_id: 0,
            device_name: [0; 32],
        };
        stream.reset_state();
        Ok(stream)
    }

    /// Create a `GpmfStream` from a raw buffer **without** checking for a leading DEVC.
    ///
    /// This is useful for unit-testing sub-structures. The entire buffer is used.
    pub fn new_unchecked(buffer: &'a [u32]) -> Self {
        GpmfStream {
            buffer,
            buffer_size_longs: buffer.len() as u32,
            pos: 0,
            last_level_pos: [0; NEST_LIMIT],
            nest_size: [0; NEST_LIMIT],
            last_seek: [0; NEST_LIMIT],
            nest_level: 0,
            device_count: 0,
            device_id: 0,
            device_name: [0; 32],
        }
    }

    /// Reset the stream cursor back to position 0, clearing all nesting state.
    ///
    /// Equivalent to `GPMF_ResetState`.
    pub fn reset_state(&mut self) {
        self.pos = 0;
        self.nest_level = 0;
        self.device_count = 0;
        self.nest_size[0] = 0;
        self.last_level_pos[0] = 0;
        self.last_seek[0] = 0;
        self.device_id = 0;
        self.device_name = [0; 32];
    }
}

// ─── Mutable variant for Modify support ──────────────────────────────────────

/// A mutable GPMF stream that owns a `&mut [u32]` buffer, allowing in-place modification.
pub struct GpmfStreamMut<'a> {
    pub(crate) buffer: &'a mut [u32],
    pub(crate) buffer_size_longs: u32,
    pub(crate) pos: u32,
    pub(crate) last_level_pos: [u32; NEST_LIMIT],
    pub(crate) nest_size: [u32; NEST_LIMIT],
    pub(crate) last_seek: [u32; NEST_LIMIT],
    pub(crate) nest_level: u32,
    pub(crate) device_count: u32,
    pub(crate) device_id: u32,
    pub(crate) device_name: [u8; 32],
}

impl<'a> GpmfStreamMut<'a> {
    /// Initialize from a mutable buffer.
    pub fn new(buffer: &'a mut [u32]) -> Result<Self, GpmfError> {
        if buffer.is_empty() {
            return Err(GpmfError::Memory);
        }

        let mut pos: usize = 0;
        while pos + 1 < buffer.len() && buffer[pos] == keys::DEVICE {
            let size = data_size(buffer[pos + 1]) >> 2;
            pos += 2 + size as usize;
        }

        if pos == 0 || pos > buffer.len() {
            return Err(GpmfError::BadStructure);
        }

        let mut stream = GpmfStreamMut {
            buffer,
            buffer_size_longs: pos as u32,
            pos: 0,
            last_level_pos: [0; NEST_LIMIT],
            nest_size: [0; NEST_LIMIT],
            last_seek: [0; NEST_LIMIT],
            nest_level: 0,
            device_count: 0,
            device_id: 0,
            device_name: [0; 32],
        };
        stream.reset_state();
        Ok(stream)
    }

    pub fn reset_state(&mut self) {
        self.pos = 0;
        self.nest_level = 0;
        self.device_count = 0;
        self.nest_size[0] = 0;
        self.last_level_pos[0] = 0;
        self.last_seek[0] = 0;
        self.device_id = 0;
        self.device_name = [0; 32];
    }

    /// Borrow a read-only GpmfStream view of this mutable stream.
    pub fn as_ref_stream(&self) -> GpmfStream<'_> {
        GpmfStream {
            buffer: self.buffer,
            buffer_size_longs: self.buffer_size_longs,
            pos: self.pos,
            last_level_pos: self.last_level_pos,
            nest_size: self.nest_size,
            last_seek: self.last_seek,
            nest_level: self.nest_level,
            device_count: self.device_count,
            device_id: self.device_id,
            device_name: self.device_name,
        }
    }
}

/// Helper to build a minimal valid GPMF buffer with one DEVC containing the supplied
/// inner KLVs (each given as a sequence of u32 words).
///
/// Useful for testing.
pub fn make_devc_buffer(inner: &[u32]) -> Vec<u32> {
    let inner_size_longs = inner.len() as u32;
    // size = 4, repeat = inner_size_longs  →  data = 4 * inner_size_longs = inner_size_bytes
    let tsr = make_type_size_count(SampleType::Nest, 4, inner_size_longs);
    let mut buf = vec![keys::DEVICE, tsr];
    buf.extend_from_slice(inner);
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_empty_buffer() {
        let result = GpmfStream::new(&[]);
        assert_eq!(result.unwrap_err(), GpmfError::Memory);
    }

    #[test]
    fn test_new_no_devc() {
        let buf = [0x41424344u32, 0x66040001]; // "ABCD" with type 'f', not DEVC
        let result = GpmfStream::new(&buf);
        assert_eq!(result.unwrap_err(), GpmfError::BadStructure);
    }

    #[test]
    fn test_new_valid_devc() {
        let dvid_tsr = make_type_size_count(SampleType::UnsignedLong, 4, 1);
        let buf = make_devc_buffer(&[keys::DEVICE_ID, dvid_tsr, 0x00000001]);
        let stream = GpmfStream::new(&buf).unwrap();
        assert_eq!(stream.pos, 0);
        assert_eq!(stream.buffer_size_longs, buf.len() as u32);
    }

    #[test]
    fn test_reset_state() {
        let dvid_tsr = make_type_size_count(SampleType::UnsignedLong, 4, 1);
        let buf = make_devc_buffer(&[keys::DEVICE_ID, dvid_tsr, 0x00000001]);
        let mut stream = GpmfStream::new(&buf).unwrap();
        stream.pos = 5;
        stream.nest_level = 3;
        stream.reset_state();
        assert_eq!(stream.pos, 0);
        assert_eq!(stream.nest_level, 0);
    }

    #[test]
    fn test_clone() {
        let dvid_tsr = make_type_size_count(SampleType::UnsignedLong, 4, 1);
        let buf = make_devc_buffer(&[keys::DEVICE_ID, dvid_tsr, 0x00000001]);
        let stream = GpmfStream::new(&buf).unwrap();
        let cloned = stream.clone();
        assert_eq!(stream.pos, cloned.pos);
        assert_eq!(stream.buffer_size_longs, cloned.buffer_size_longs);
    }
}
