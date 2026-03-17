//! Huffman decompression for GPMF compressed payloads.
//!
//! Corresponds to `GPMF_Decompress`, `GPMF_DecompressedSize`, `GPMF_AllocCodebook`,
//! and `GPMF_FreeCodebook` in the C library.

use crate::stream::GpmfStream;
use crate::types::*;

/// A single entry in the Huffman codebook.
#[derive(Debug, Clone, Copy, Default)]
pub struct CodebookEntry {
    /// Value to store.
    pub value: i16,
    /// 0 to 128+ bytes to skip before store (leading zeros).
    pub offset: u8,
    /// 1 to 16 or 32 (if escape code > 16 then read from bitstream).
    pub bits_used: u8,
    /// Bytes stored in value: 0, 1, or 2.
    pub bytes_stored: i8,
    /// 0 = OK, -1 = valid code, 1 = end.
    pub command: i8,
}

/// The Huffman codebook used for GPMF decompression.
#[derive(Debug, Clone)]
pub struct Codebook {
    pub entries: Vec<CodebookEntry>,
}

impl Codebook {
    /// Allocate and initialise an empty codebook.
    pub fn new() -> Self {
        Codebook {
            entries: Vec::new(),
        }
    }
}

impl Default for Codebook {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> GpmfStream<'a> {
    /// Return the decompressed size (in bytes) for the current compressed KLV entry.
    ///
    /// Equivalent to `GPMF_DecompressedSize`.
    pub fn decompressed_size(&self) -> Result<u32, GpmfError> {
        if self.pos + 2 >= self.buffer_size_longs {
            return Err(GpmfError::BadStructure);
        }
        let tsr = self.buffer[self.pos as usize + 1];
        let st = SampleType::from_u8(sample_type_raw(tsr));
        if st != SampleType::Compressed {
            return Err(GpmfError::BadStructure);
        }

        // The inner type-size-repeat word is at pos+2
        let inner_tsr = self.buffer[self.pos as usize + 2];
        let inner_size = sample_size(inner_tsr) * sample_repeat(inner_tsr);
        let aligned = (inner_size + 3) & !3;
        // Add 4 bytes for the inner TSR word itself
        Ok(aligned + 4)
    }

    /// Decompress the current compressed KLV entry into `output`.
    ///
    /// This is a simplified implementation. Full Huffman decompression from the C library
    /// requires the codebook built from the stream's quantization tables.
    ///
    /// Equivalent to `GPMF_Decompress`.
    pub fn decompress(&self, output: &mut [u32]) -> Result<(), GpmfError> {
        if self.pos + 2 >= self.buffer_size_longs {
            return Err(GpmfError::BadStructure);
        }

        let tsr = self.buffer[self.pos as usize + 1];
        let st = SampleType::from_u8(sample_type_raw(tsr));
        if st != SampleType::Compressed {
            return Err(GpmfError::BadStructure);
        }

        let needed = self.decompressed_size()? as usize;
        let needed_longs = (needed + 3) / 4;
        if output.len() < needed_longs {
            return Err(GpmfError::Memory);
        }

        // Copy the inner TSR
        output[0] = self.buffer[self.pos as usize + 2];

        // For uncompressed fallback: if the compressed data size matches the inner size,
        // it was stored uncompressed. Copy the data directly.
        let _outer_data_bytes = data_packed_size(tsr) as usize;
        let inner_tsr = self.buffer[self.pos as usize + 2];
        let inner_data_bytes = (sample_size(inner_tsr) * sample_repeat(inner_tsr)) as usize;
        let inner_aligned_longs = (inner_data_bytes + 3) / 4;

        // The compressed payload starts after the outer KLV header (2 words) and inner TSR (1 word)
        let src_start = self.pos as usize + 3;
        let src_longs_available = if src_start < self.buffer.len() {
            self.buffer.len() - src_start
        } else {
            0
        };

        // Check if this is actually just stored (not truly compressed)
        let outer_total_longs = data_size(tsr) as usize / 4;
        if outer_total_longs >= 1 + inner_aligned_longs && src_longs_available >= inner_aligned_longs {
            // Direct copy fallback
            let copy_longs = inner_aligned_longs.min(output.len() - 1).min(src_longs_available);
            output[1..1 + copy_longs].copy_from_slice(&self.buffer[src_start..src_start + copy_longs]);
            return Ok(());
        }

        // True Huffman decompression would happen here.
        // This is a stub — full implementation would parse the bitstream using the codebook.
        Err(GpmfError::TypeNotSupported)
    }

    /// Free any allocated codebook handle. In Rust this is a no-op (RAII handles cleanup).
    pub fn free_codebook(&mut self) {
        // No-op: Rust's ownership model handles this.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_codebook_new() {
        let cb = Codebook::new();
        assert!(cb.entries.is_empty());
    }

    #[test]
    fn test_codebook_default() {
        let cb = Codebook::default();
        assert!(cb.entries.is_empty());
    }

    #[test]
    fn test_decompressed_size_non_compressed() {
        // A non-compressed KLV should error
        let dvid_tsr = make_type_size_count(SampleType::UnsignedLong, 4, 1);
        let buf = vec![keys::DEVICE_ID, dvid_tsr, 1u32];
        let stream = GpmfStream::new_unchecked(&buf);
        assert_eq!(stream.decompressed_size().unwrap_err(), GpmfError::BadStructure);
    }
}
