//! Complex type utilities for GPMF.
//!
//! Corresponds to `GPMF_ExpandComplexTYPE` and `GPMF_SizeOfComplexTYPE` in the C library.

use crate::types::{GpmfError, SampleType};

/// Expand a complex TYPE string like `"f[8]L"` into a simple format `"ffffffffL"`.
///
/// Returns the number of characters written to `dst`.
pub fn expand_complex_type(src: &[u8], dst: &mut [u8]) -> Result<usize, GpmfError> {
    let mut i = 0usize;
    let mut k = 0usize;

    while i < src.len() && k < dst.len() {
        if src[i] == b'[' && i > 0 {
            // Parse the repeat count between [ and ]
            let mut j = 1usize;
            let mut count = 0u32;
            while i + j < src.len() && src[i + j] >= b'0' && src[i + j] <= b'9' {
                count = count * 10 + (src[i + j] - b'0') as u32;
                j += 1;
            }

            if count > 1 {
                // We already output the first instance; output count-1 more copies.
                for _ in 1..count {
                    if k >= dst.len() {
                        return Err(GpmfError::Memory);
                    }
                    dst[k] = src[i - 1];
                    k += 1;
                }
                if k >= dst.len() {
                    return Err(GpmfError::Memory);
                }
            }

            i += j;
            if i < src.len() && src[i] == b']' {
                i += 1;
            }
        } else {
            dst[k] = src[i];
            if dst[k] == 0 {
                break;
            }
            i += 1;
            k += 1;
        }
    }

    if k >= dst.len() {
        return Err(GpmfError::Memory);
    }

    if k < dst.len() {
        dst[k] = 0;
    }

    Ok(k)
}

/// Compute the total size (in bytes) of a complex type given its expanded (or unexpanded) type string.
pub fn size_of_complex_type(type_array: &[u8]) -> u32 {
    // Check if expansion is needed
    let needs_expand = type_array.iter().any(|&b| b == b'[');

    let (expanded, len) = if needs_expand {
        let mut buf = [0u8; 64];
        match expand_complex_type(type_array, &mut buf) {
            Ok(n) => (buf, n),
            Err(_) => return 0,
        }
    } else {
        let mut buf = [0u8; 64];
        let len = type_array.len().min(64);
        buf[..len].copy_from_slice(&type_array[..len]);
        (buf, len)
    };

    let mut size = 0u32;
    for i in 0..len {
        let b = expanded[i];
        if b == 0 {
            break;
        }
        let st = SampleType::from_u8(b);
        let ts = st.size_of();
        if ts < 1 {
            return 0;
        }
        size += ts;
    }

    size
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_expand_simple() {
        // "fL" → "fL" (no expansion needed)
        let src = b"fL";
        let mut dst = [0u8; 64];
        let n = expand_complex_type(src, &mut dst).unwrap();
        assert_eq!(&dst[..n], b"fL");
    }

    #[test]
    fn test_expand_with_array() {
        // "f[3]L" → "fffL"
        let src = b"f[3]L";
        let mut dst = [0u8; 64];
        let n = expand_complex_type(src, &mut dst).unwrap();
        assert_eq!(&dst[..n], b"fffL");
    }

    #[test]
    fn test_expand_with_large_array() {
        // "f[8]L" → "ffffffffL"
        let src = b"f[8]L";
        let mut dst = [0u8; 64];
        let n = expand_complex_type(src, &mut dst).unwrap();
        assert_eq!(n, 9);
        assert_eq!(&dst[..n], b"ffffffffL");
    }

    #[test]
    fn test_expand_multiple_arrays() {
        // "s[2]f[3]" → "ssfffL" wait — "s[2]f[3]" → "ssfff"
        let src = b"s[2]f[3]";
        let mut dst = [0u8; 64];
        let n = expand_complex_type(src, &mut dst).unwrap();
        assert_eq!(&dst[..n], b"ssfff");
    }

    #[test]
    fn test_size_of_complex_type_simple() {
        // "fL" → float(4) + UnsignedLong(4) = 8
        assert_eq!(size_of_complex_type(b"fL"), 8);
    }

    #[test]
    fn test_size_of_complex_type_expanded() {
        // "f[3]L" → 3*4 + 4 = 16
        assert_eq!(size_of_complex_type(b"f[3]L"), 16);
    }

    #[test]
    fn test_size_of_complex_type_8_floats_plus_long() {
        // "f[8]L" → 8*4 + 4 = 36
        assert_eq!(size_of_complex_type(b"f[8]L"), 36);
    }
}
