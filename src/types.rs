//! Core types, enums, constants, and utility functions for GPMF parsing.
//!
//! This module corresponds to `GPMF_common.h` in the original C library.

use std::fmt;

// ─── Nest limit ──────────────────────────────────────────────────────────────

/// Maximum nesting depth for GPMF structures.
pub const NEST_LIMIT: usize = 16;

// ─── Error type ──────────────────────────────────────────────────────────────

/// Errors returned by GPMF parser operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpmfError {
    /// NULL pointer or insufficient memory.
    Memory,
    /// Non-compliant GPMF structure detected.
    BadStructure,
    /// Reached the end of the provided buffer.
    BufferEnd,
    /// Find failed to return the requested data, but structure is valid.
    Find,
    /// Reached the end of a search at the current nest level.
    Last,
    /// A needed TYPE tuple is missing or has unsupported elements.
    TypeNotSupported,
    /// Scaling for a non-scaling type.
    ScaleNotSupported,
    /// A SCAL tuple has a mismatching element count.
    ScaleCount,
    /// Potentially valid data with a new or unknown type.
    UnknownType,
    /// Internal / reserved error.
    Reserved,
}

impl fmt::Display for GpmfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GpmfError::Memory => write!(f, "Memory error"),
            GpmfError::BadStructure => write!(f, "Bad GPMF structure"),
            GpmfError::BufferEnd => write!(f, "Buffer end reached"),
            GpmfError::Find => write!(f, "Find failed"),
            GpmfError::Last => write!(f, "End of search at current level"),
            GpmfError::TypeNotSupported => write!(f, "Type not supported"),
            GpmfError::ScaleNotSupported => write!(f, "Scale not supported"),
            GpmfError::ScaleCount => write!(f, "Scale count mismatch"),
            GpmfError::UnknownType => write!(f, "Unknown type"),
            GpmfError::Reserved => write!(f, "Reserved key"),
        }
    }
}

impl std::error::Error for GpmfError {}

// ─── Sample types ────────────────────────────────────────────────────────────

/// GPMF data type tags (stored in the type byte of the KLV length word).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum SampleType {
    StringAscii = b'c',
    SignedByte = b'b',
    UnsignedByte = b'B',
    SignedShort = b's',
    UnsignedShort = b'S',
    Float = b'f',
    FourCC = b'F',
    SignedLong = b'l',
    UnsignedLong = b'L',
    Q15_16FixedPoint = b'q',
    Q31_32FixedPoint = b'Q',
    Signed64BitInt = b'j',
    Unsigned64BitInt = b'J',
    Double = b'd',
    StringUtf8 = b'u',
    UtcDateTime = b'U',
    Guid = b'G',
    Complex = b'?',
    Compressed = b'#',
    Nest = 0,
    Empty = 0xfe,
    Error = 0xff,
}

impl SampleType {
    /// Convert a raw u8 to a `SampleType`, returning `SampleType::Error` for unknowns.
    pub fn from_u8(v: u8) -> Self {
        match v {
            b'c' => SampleType::StringAscii,
            b'b' => SampleType::SignedByte,
            b'B' => SampleType::UnsignedByte,
            b's' => SampleType::SignedShort,
            b'S' => SampleType::UnsignedShort,
            b'f' => SampleType::Float,
            b'F' => SampleType::FourCC,
            b'l' => SampleType::SignedLong,
            b'L' => SampleType::UnsignedLong,
            b'q' => SampleType::Q15_16FixedPoint,
            b'Q' => SampleType::Q31_32FixedPoint,
            b'j' => SampleType::Signed64BitInt,
            b'J' => SampleType::Unsigned64BitInt,
            b'd' => SampleType::Double,
            b'u' => SampleType::StringUtf8,
            b'U' => SampleType::UtcDateTime,
            b'G' => SampleType::Guid,
            b'?' => SampleType::Complex,
            b'#' => SampleType::Compressed,
            0 => SampleType::Nest,
            0xfe => SampleType::Empty,
            _ => SampleType::Error,
        }
    }

    /// Return the size in bytes of a single element of this type, or 0 for unknown/unsized.
    pub fn size_of(self) -> u32 {
        match self {
            SampleType::StringAscii | SampleType::SignedByte | SampleType::UnsignedByte => 1,
            SampleType::SignedShort | SampleType::UnsignedShort => 2,
            SampleType::Float | SampleType::FourCC | SampleType::SignedLong | SampleType::UnsignedLong
            | SampleType::Q15_16FixedPoint => 4,
            SampleType::Q31_32FixedPoint | SampleType::Double | SampleType::Signed64BitInt
            | SampleType::Unsigned64BitInt => 8,
            SampleType::Guid | SampleType::UtcDateTime => 16,
            _ => 0,
        }
    }

    /// Return the endian swap unit size (for byte-swapping from big-endian to native).
    /// A return of 1 means ‟no swap needed". A return of -1 means ‟unsupported".
    pub fn endian_size(self) -> i32 {
        match self {
            SampleType::StringAscii
            | SampleType::SignedByte
            | SampleType::UnsignedByte
            | SampleType::StringUtf8
            | SampleType::FourCC
            | SampleType::Guid
            | SampleType::UtcDateTime => 1,

            SampleType::SignedShort | SampleType::UnsignedShort => 2,

            SampleType::Float
            | SampleType::SignedLong
            | SampleType::UnsignedLong
            | SampleType::Q15_16FixedPoint => 4,

            SampleType::Q31_32FixedPoint
            | SampleType::Double
            | SampleType::Signed64BitInt
            | SampleType::Unsigned64BitInt => 8,

            _ => -1,
        }
    }
}

// ─── Levels (bitflags) ──────────────────────────────────────────────────────

/// Navigation level flags, matching `GPMF_LEVELS` in the C library.
///
/// These can be OR-ed together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Levels(pub u32);

impl Levels {
    /// Search or validate within the current GPMF nest level only.
    pub const CURRENT: Levels = Levels(0);
    /// Search or validate recursing all levels.
    pub const RECURSE: Levels = Levels(1);
    /// Ignore minor errors like unknown data types if structure is valid.
    pub const TOLERANT: Levels = Levels(2);

    pub fn contains(self, other: Levels) -> bool {
        (self.0 & other.0) == other.0
    }
}

impl std::ops::BitOr for Levels {
    type Output = Levels;
    fn bitor(self, rhs: Self) -> Self::Output {
        Levels(self.0 | rhs.0)
    }
}

impl std::ops::BitAnd for Levels {
    type Output = Levels;
    fn bitand(self, rhs: Self) -> Self::Output {
        Levels(self.0 & rhs.0)
    }
}

// ─── FourCC helpers / macros ─────────────────────────────────────────────────

/// Build a FourCC u32 from four ASCII bytes (big-endian tag, matching the C `MAKEID` macro).
#[macro_export]
macro_rules! make_id {
    ($a:expr, $b:expr, $c:expr, $d:expr) => {
        ((($a as u32) << 24) | (($b as u32) << 16) | (($c as u32) << 8) | ($d as u32))
    };
}

/// Check whether all four bytes of a FourCC are valid ASCII alphanumeric or space.
pub fn is_valid_fourcc(a: u32) -> bool {
    fn valid_byte(b: u8) -> bool {
        b.is_ascii_alphanumeric() || b == b' '
    }
    valid_byte((a >> 24) as u8)
        && valid_byte((a >> 16) as u8)
        && valid_byte((a >> 8) as u8)
        && valid_byte(a as u8)
}

/// Format a FourCC as a 4-char ASCII string (for debug output).
pub fn fourcc_to_string(k: u32) -> String {
    let bytes = k.to_be_bytes();
    String::from_utf8_lossy(&bytes).to_string()
}

// ─── KLV bit-field accessors ─────────────────────────────────────────────────

/// Extract the type byte from the 32-bit type-size-repeat word.
#[inline]
pub fn sample_type_raw(tsr: u32) -> u8 {
    (tsr >> 24) as u8
}

/// Extract the sample struct size (in bytes) from the type-size-repeat word.
#[inline]
pub fn sample_size(tsr: u32) -> u32 {
    ((tsr >> 16) & 0xFF) as u32
}

/// Extract the repeat count from the type-size-repeat word.
#[inline]
pub fn sample_repeat(tsr: u32) -> u32 {
    tsr & 0xFFFF
}

/// Compute total data size in bytes (struct_size * repeat), aligned to 4 bytes.
#[inline]
pub fn data_size(tsr: u32) -> u32 {
    let raw = sample_size(tsr) * sample_repeat(tsr);
    (raw + 3) & !3
}

/// Compute total data size in bytes (struct_size * repeat), NOT aligned.
#[inline]
pub fn data_packed_size(tsr: u32) -> u32 {
    sample_size(tsr) * sample_repeat(tsr)
}

/// Construct a type-size-repeat word from components.
#[inline]
pub fn make_type_size_count(typ: SampleType, size: u32, count: u32) -> u32 {
    ((typ as u32) << 24) | ((size & 0xFF) << 16) | (count & 0xFFFF)
}

// ─── Well-known FourCC keys ──────────────────────────────────────────────────

pub mod keys {
    use crate::make_id;

    pub const DEVICE: u32 = make_id!(b'D', b'E', b'V', b'C');
    pub const DEVICE_ID: u32 = make_id!(b'D', b'V', b'I', b'D');
    pub const DEVICE_NAME: u32 = make_id!(b'D', b'V', b'N', b'M');
    pub const STREAM: u32 = make_id!(b'S', b'T', b'R', b'M');
    pub const STREAM_NAME: u32 = make_id!(b'S', b'T', b'N', b'M');
    pub const SI_UNITS: u32 = make_id!(b'S', b'I', b'U', b'N');
    pub const UNITS: u32 = make_id!(b'U', b'N', b'I', b'T');
    pub const MATRIX: u32 = make_id!(b'M', b'T', b'R', b'X');
    pub const ORIENTATION_IN: u32 = make_id!(b'O', b'R', b'I', b'N');
    pub const ORIENTATION_OUT: u32 = make_id!(b'O', b'R', b'I', b'O');
    pub const SCALE: u32 = make_id!(b'S', b'C', b'A', b'L');
    pub const TYPE: u32 = make_id!(b'T', b'Y', b'P', b'E');
    pub const TOTAL_SAMPLES: u32 = make_id!(b'T', b'S', b'M', b'P');
    pub const TICK: u32 = make_id!(b'T', b'I', b'C', b'K');
    pub const TOCK: u32 = make_id!(b'T', b'O', b'C', b'K');
    pub const TIME_OFFSET: u32 = make_id!(b'T', b'I', b'M', b'O');
    pub const TIME_STAMP: u32 = make_id!(b'S', b'T', b'M', b'P');
    pub const TIME_STAMPS: u32 = make_id!(b'S', b'T', b'P', b'S');
    pub const PREFORMATTED: u32 = make_id!(b'P', b'F', b'R', b'M');
    pub const TEMPERATURE_C: u32 = make_id!(b'T', b'M', b'P', b'C');
    pub const EMPTY_PAYLOADS: u32 = make_id!(b'E', b'M', b'P', b'T');
    pub const QUANTIZE: u32 = make_id!(b'Q', b'U', b'A', b'N');
    pub const VERSION: u32 = make_id!(b'V', b'E', b'R', b'S');
    pub const FREESPACE: u32 = make_id!(b'F', b'R', b'E', b'E');
    pub const REMARK: u32 = make_id!(b'R', b'M', b'R', b'K');
    pub const END: u32 = 0;

    /// All reserved keys that the GPMF specification defines.
    pub static RESERVED_KEYS: &[u32] = &[
        DEVICE, DEVICE_ID, DEVICE_NAME, STREAM, STREAM_NAME, SI_UNITS, UNITS, SCALE, TYPE,
        TOTAL_SAMPLES, TICK, TOCK, EMPTY_PAYLOADS, REMARK, MATRIX, ORIENTATION_IN,
        ORIENTATION_OUT, TIME_STAMP, TIME_STAMPS, PREFORMATTED, TEMPERATURE_C, FREESPACE,
    ];

    /// Returns true if the key is a reserved (GoPro-defined) key.
    pub fn is_reserved(key: u32) -> bool {
        RESERVED_KEYS.contains(&key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sample_type_from_u8() {
        assert_eq!(SampleType::from_u8(b'f'), SampleType::Float);
        assert_eq!(SampleType::from_u8(b'L'), SampleType::UnsignedLong);
        assert_eq!(SampleType::from_u8(0), SampleType::Nest);
        assert_eq!(SampleType::from_u8(0x42), SampleType::UnsignedByte); // 'B'
        assert_eq!(SampleType::from_u8(0x01), SampleType::Error);
    }

    #[test]
    fn test_sizeof_type() {
        assert_eq!(SampleType::Float.size_of(), 4);
        assert_eq!(SampleType::Double.size_of(), 8);
        assert_eq!(SampleType::SignedByte.size_of(), 1);
        assert_eq!(SampleType::SignedShort.size_of(), 2);
        assert_eq!(SampleType::Guid.size_of(), 16);
        assert_eq!(SampleType::Nest.size_of(), 0);
        assert_eq!(SampleType::Complex.size_of(), 0);
    }

    #[test]
    fn test_is_valid_fourcc() {
        assert!(is_valid_fourcc(make_id!(b'D', b'E', b'V', b'C')));
        assert!(is_valid_fourcc(make_id!(b'A', b'C', b'C', b'L')));
        assert!(is_valid_fourcc(make_id!(b'G', b'P', b'S', b'5')));
        assert!(!is_valid_fourcc(0));
        assert!(!is_valid_fourcc(0x01020304));
    }

    #[test]
    fn test_fourcc_to_string() {
        assert_eq!(fourcc_to_string(keys::DEVICE), "DEVC");
        assert_eq!(fourcc_to_string(keys::STREAM), "STRM");
    }

    #[test]
    fn test_tsr_accessors() {
        // Type 'f' (0x66), size 12, repeat 100
        let tsr = make_type_size_count(SampleType::Float, 12, 100);
        assert_eq!(sample_type_raw(tsr), b'f');
        assert_eq!(sample_size(tsr), 12);
        assert_eq!(sample_repeat(tsr), 100);
        assert_eq!(data_packed_size(tsr), 1200);
        assert_eq!(data_size(tsr), 1200); // already aligned — 1200 is multiple of 4
    }

    #[test]
    fn test_data_size_alignment() {
        // size=3, repeat=1 → raw=3 → aligned=4
        let tsr = make_type_size_count(SampleType::SignedByte, 3, 1);
        assert_eq!(data_packed_size(tsr), 3);
        assert_eq!(data_size(tsr), 4);
    }

    #[test]
    fn test_levels_bitflags() {
        let l = Levels::RECURSE | Levels::TOLERANT;
        assert!(l.contains(Levels::RECURSE));
        assert!(l.contains(Levels::TOLERANT));
        // CURRENT is 0, so contains(CURRENT) is always true by definition
        assert!(l.contains(Levels::CURRENT));
        // Verify CURRENT alone does NOT contain RECURSE
        assert!(!Levels::CURRENT.contains(Levels::RECURSE));
        assert!(!Levels::CURRENT.contains(Levels::TOLERANT));
    }

    #[test]
    fn test_reserved_keys() {
        assert!(keys::is_reserved(keys::DEVICE));
        assert!(keys::is_reserved(keys::SCALE));
        assert!(!keys::is_reserved(make_id!(b'A', b'C', b'C', b'L')));
    }
}
