//! Integration test: build a realistic multi-device, multi-stream GPMF payload
//! and exercise the parser end-to-end.

use gpmf_parser::*;
use gpmf_parser::types::*;

/// Helper: build a type-size-repeat u32 word.
fn tsr(st: SampleType, size: u32, repeat: u32) -> u32 {
    make_type_size_count(st, size, repeat)
}

/// Encode bytes into u32 words (packing 4 bytes per u32, big-endian byte order in each word).
///
/// In GPMF, the buffer is a slice of u32 words. The data payload bytes are laid out
/// sequentially and packed into u32 words. On the host, each u32 word stores 4 bytes.
/// Since the parser reads `raw_data()` by reinterpreting the u32 slice as bytes using
/// the host byte order, we need to pack the bytes such that when the u32 slice is
/// reinterpreted as a byte array on the host, the bytes come out in the correct order.
fn pack_bytes(bytes: &[u8]) -> Vec<u32> {
    let mut result = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let b0 = if i < bytes.len() { bytes[i] } else { 0 };
        let b1 = if i + 1 < bytes.len() { bytes[i + 1] } else { 0 };
        let b2 = if i + 2 < bytes.len() { bytes[i + 2] } else { 0 };
        let b3 = if i + 3 < bytes.len() { bytes[i + 3] } else { 0 };
        // The bytes should appear at offsets [0,1,2,3] when the u32 is reinterpreted as bytes.
        // On the host, the native u32 byte order determines position.
        let word = u32::from_ne_bytes([b0, b1, b2, b3]);
        result.push(word);
        i += 4;
    }
    result
}

/// Encode a big-endian i16 value as 2 bytes.
fn be_i16(v: i16) -> [u8; 2] {
    v.to_be_bytes()
}

/// Encode a big-endian i32 value as 4 bytes.
fn be_i32(v: i32) -> [u8; 4] {
    v.to_be_bytes()
}

/// Encode a big-endian u32 value as 4 bytes.
fn be_u32(v: u32) -> [u8; 4] {
    v.to_be_bytes()
}

/// Encode a big-endian f32 value as 4 bytes.
fn be_f32(v: f32) -> [u8; 4] {
    v.to_be_bytes()
}

/// Build a realistic GPMF buffer with one device:
///   DEVC:
///     DVID = 1
///     DVNM = "Camera1"
///     STRM: STNM="Accl", SCAL=100(signed long), ACCL data (3-axis signed short, 2 samples)
///     STRM: STNM="Gyro", SCAL=1000(signed long), GYRO data (3-axis signed short, 1 sample)
fn build_payload() -> Vec<u32> {
    let mut payload = Vec::new();

    // ─── Device 1 contents ───────────────────────────────────

    let mut dev1_inner = Vec::new();

    // DVID: type='L', size=4, repeat=1, val=1 (big-endian)
    dev1_inner.push(keys::DEVICE_ID);
    dev1_inner.push(tsr(SampleType::UnsignedLong, 4, 1));
    dev1_inner.extend_from_slice(&pack_bytes(&be_u32(1)));

    // DVNM: type='c', size=7, repeat=1, val="Camera1" + pad
    // 7 bytes → aligned = 8 → 2 u32 words
    dev1_inner.push(keys::DEVICE_NAME);
    dev1_inner.push(tsr(SampleType::StringAscii, 7, 1));
    dev1_inner.extend_from_slice(&pack_bytes(b"Camera1\0"));

    // ── STRM 1: Accelerometer ────────────────────────────────
    let mut strm1_inner = Vec::new();

    // STNM: "Accl"
    strm1_inner.push(keys::STREAM_NAME);
    strm1_inner.push(tsr(SampleType::StringAscii, 4, 1));
    strm1_inner.extend_from_slice(&pack_bytes(b"Accl"));

    // SCAL: signed long, value = 100 (big-endian)
    strm1_inner.push(keys::SCALE);
    strm1_inner.push(tsr(SampleType::SignedLong, 4, 1));
    strm1_inner.extend_from_slice(&pack_bytes(&be_i32(100)));

    // ACCL: signed short, struct_size=6 (3 shorts), repeat=2
    // 2 samples × 6 bytes = 12 bytes = 3 u32 words
    let accl_key = make_id!(b'A', b'C', b'C', b'L');
    strm1_inner.push(accl_key);
    strm1_inner.push(tsr(SampleType::SignedShort, 6, 2));
    // Sample 1: x=1000, y=0, z=980
    // Sample 2: x=-500, y=200, z=981
    let mut accl_bytes = Vec::new();
    accl_bytes.extend_from_slice(&be_i16(1000));
    accl_bytes.extend_from_slice(&be_i16(0));
    accl_bytes.extend_from_slice(&be_i16(980));
    accl_bytes.extend_from_slice(&be_i16(-500));
    accl_bytes.extend_from_slice(&be_i16(200));
    accl_bytes.extend_from_slice(&be_i16(981));
    strm1_inner.extend_from_slice(&pack_bytes(&accl_bytes));

    let strm1_size = strm1_inner.len() as u32;
    let mut strm1 = vec![keys::STREAM, tsr(SampleType::Nest, 4, strm1_size)];
    strm1.extend_from_slice(&strm1_inner);

    dev1_inner.extend_from_slice(&strm1);

    // ── STRM 2: Gyroscope ────────────────────────────────────
    let mut strm2_inner = Vec::new();

    strm2_inner.push(keys::STREAM_NAME);
    strm2_inner.push(tsr(SampleType::StringAscii, 4, 1));
    strm2_inner.extend_from_slice(&pack_bytes(b"Gyro"));

    strm2_inner.push(keys::SCALE);
    strm2_inner.push(tsr(SampleType::SignedLong, 4, 1));
    strm2_inner.extend_from_slice(&pack_bytes(&be_i32(1000)));

    let gyro_key = make_id!(b'G', b'Y', b'R', b'O');
    strm2_inner.push(gyro_key);
    strm2_inner.push(tsr(SampleType::SignedShort, 6, 1));
    // 1 sample: x=100, y=-50, z=300 → 6 bytes → 2 u32 (padded)
    let mut gyro_bytes = Vec::new();
    gyro_bytes.extend_from_slice(&be_i16(100));
    gyro_bytes.extend_from_slice(&be_i16(-50));
    gyro_bytes.extend_from_slice(&be_i16(300));
    gyro_bytes.extend_from_slice(&[0, 0]); // padding to align to 4 bytes
    strm2_inner.extend_from_slice(&pack_bytes(&gyro_bytes));

    let strm2_size = strm2_inner.len() as u32;
    let mut strm2 = vec![keys::STREAM, tsr(SampleType::Nest, 4, strm2_size)];
    strm2.extend_from_slice(&strm2_inner);

    dev1_inner.extend_from_slice(&strm2);

    // DEVC wrapper
    let dev1_size = dev1_inner.len() as u32;
    payload.push(keys::DEVICE);
    payload.push(tsr(SampleType::Nest, 4, dev1_size));
    payload.extend_from_slice(&dev1_inner);

    payload
}

#[test]
fn test_validate_payload() {
    let buf = build_payload();
    let mut stream = GpmfStream::new(&buf).unwrap();
    stream.validate(Levels::RECURSE).unwrap();
}

#[test]
fn test_navigate_all_streams() {
    let buf = build_payload();
    let mut stream = GpmfStream::new(&buf).unwrap();

    // Find first STRM
    stream.find_next(keys::STREAM, Levels::RECURSE).unwrap();
    assert_eq!(stream.key(), keys::STREAM);

    // Find second STRM
    stream.find_next(keys::STREAM, Levels::RECURSE).unwrap();
    assert_eq!(stream.key(), keys::STREAM);
}

#[test]
fn test_find_accl_and_read() {
    let buf = build_payload();
    let mut stream = GpmfStream::new(&buf).unwrap();

    let accl_key = make_id!(b'A', b'C', b'C', b'L');
    stream.find_next(accl_key, Levels::RECURSE).unwrap();

    assert_eq!(stream.sample_type(), SampleType::SignedShort);
    assert_eq!(stream.struct_size(), 6);
    assert_eq!(stream.repeat(), 2);
    assert_eq!(stream.elements_in_struct(), 3);

    // Read formatted data — should byte-swap from big-endian to native
    let mut out = vec![0u8; 12]; // 6 bytes * 2 samples
    stream.formatted_data(&mut out, 0, 2).unwrap();

    // First sample, first axis
    let x = i16::from_ne_bytes([out[0], out[1]]);
    assert_eq!(x, 1000);

    let y = i16::from_ne_bytes([out[2], out[3]]);
    assert_eq!(y, 0);

    let z = i16::from_ne_bytes([out[4], out[5]]);
    assert_eq!(z, 980);

    // Second sample
    let x2 = i16::from_ne_bytes([out[6], out[7]]);
    assert_eq!(x2, -500);
}

#[test]
fn test_find_gyro_and_read_scaled() {
    let buf = build_payload();
    let mut stream = GpmfStream::new(&buf).unwrap();

    let gyro_key = make_id!(b'G', b'Y', b'R', b'O');
    stream.find_next(gyro_key, Levels::RECURSE).unwrap();

    assert_eq!(stream.elements_in_struct(), 3);
    assert_eq!(stream.repeat(), 1);

    let mut scaled = vec![0.0f64; 3];
    stream.scaled_data(&mut scaled, 0, 1).unwrap();

    // x=100/1000=0.1, y=-50/1000=-0.05, z=300/1000=0.3
    assert!((scaled[0] - 0.1).abs() < 0.001, "x: {}", scaled[0]);
    assert!((scaled[1] - (-0.05)).abs() < 0.001, "y: {}", scaled[1]);
    assert!((scaled[2] - 0.3).abs() < 0.001, "z: {}", scaled[2]);
}

#[test]
fn test_device_info_tracking() {
    let buf = build_payload();
    let mut stream = GpmfStream::new(&buf).unwrap();

    // Navigate into DEVC → DVID
    stream.find_next(keys::DEVICE_ID, Levels::RECURSE).unwrap();
    assert_eq!(stream.device_id(), 1);

    // Next should get DVNM
    stream.next(Levels::CURRENT | Levels::TOLERANT).unwrap();
    assert_eq!(stream.key(), keys::DEVICE_NAME);
    assert_eq!(stream.device_name(), "Camera1");
}

#[test]
fn test_find_prev_scal_from_accl() {
    let buf = build_payload();
    let mut stream = GpmfStream::new(&buf).unwrap();

    let accl_key = make_id!(b'A', b'C', b'C', b'L');
    stream.find_next(accl_key, Levels::RECURSE).unwrap();

    // Find SCAL backward from ACCL
    stream
        .find_prev(keys::SCALE, Levels::CURRENT | Levels::TOLERANT)
        .unwrap();
    assert_eq!(stream.key(), keys::SCALE);
    assert_eq!(stream.sample_type(), SampleType::SignedLong);

    // Read scale value
    let mut out = [0u8; 4];
    stream.formatted_data(&mut out, 0, 1).unwrap();
    let scale = i32::from_ne_bytes(out);
    assert_eq!(scale, 100);
}

#[test]
fn test_reset_and_re_navigate() {
    let buf = build_payload();
    let mut stream = GpmfStream::new(&buf).unwrap();

    // Navigate deep
    let accl_key = make_id!(b'A', b'C', b'C', b'L');
    stream.find_next(accl_key, Levels::RECURSE).unwrap();
    assert_eq!(stream.key(), accl_key);

    // Reset
    stream.reset_state();
    assert_eq!(stream.nest_level(), 0);

    // Navigate again
    stream.find_next(accl_key, Levels::RECURSE).unwrap();
    assert_eq!(stream.key(), accl_key);
}

#[test]
fn test_payload_sample_count() {
    let buf = build_payload();
    let mut stream = GpmfStream::new(&buf).unwrap();

    let accl_key = make_id!(b'A', b'C', b'C', b'L');
    stream.find_next(accl_key, Levels::RECURSE).unwrap();

    // ACCL has repeat=2 but is a single KLV, so sample count = 2
    let count = stream.payload_sample_count();
    assert_eq!(count, 2);
}

#[test]
fn test_raw_data_size() {
    let buf = build_payload();
    let mut stream = GpmfStream::new(&buf).unwrap();

    let accl_key = make_id!(b'A', b'C', b'C', b'L');
    stream.find_next(accl_key, Levels::RECURSE).unwrap();

    // 6 bytes * 2 samples = 12 bytes
    assert_eq!(stream.raw_data_size(), 12);
}
