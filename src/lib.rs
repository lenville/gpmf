//! # gpmf-parser
//!
//! A pure-Rust implementation of the GoPro GPMF (General Purpose Metadata Format) parser.
//!
//! This crate is a faithful port of the C library at
//! <https://github.com/gopro/gpmf-parser>, providing the same functionality with
//! idiomatic Rust types (Result, enums, slices).
//!
//! ## Quick Start
//!
//! ```rust,ignore
//! use gpmf_parser::{GpmfStream, Levels, SampleType, keys};
//!
//! // `raw` is a &[u32] buffer containing GPMF data (starting with DEVC).
//! let mut stream = GpmfStream::new(raw).expect("invalid GPMF");
//!
//! // Validate
//! stream.validate(Levels::RECURSE).expect("structure error");
//!
//! // Navigate to accelerometer data
//! let accl = gpmf_parser::make_id!(b'A', b'C', b'C', b'L');
//! stream.find_next(accl, Levels::RECURSE).unwrap();
//!
//! // Extract scaled data
//! let mut values = vec![0.0f64; stream.elements_in_struct() as usize];
//! stream.scaled_data(&mut values, 0, 1).unwrap();
//! ```

pub mod types;
pub mod stream;
pub mod complex;
pub mod parser;
pub mod accessor;
pub mod data;
pub mod modify;
pub mod compress;

// Re-export the most commonly used items at the crate root.
pub use types::{GpmfError, SampleType, Levels, keys, is_valid_fourcc, fourcc_to_string};
pub use stream::{GpmfStream, GpmfStreamMut};
pub use compress::Codebook;
