//! Checksums (CRC32 + 64-bit frame hash) and varint/ZigZag encoding utilities.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrismError {
    InvalidMagic,
    UnsupportedVersion(u8),
    TruncatedInput(&'static str),
    CorruptStream(&'static str),
    ChecksumMismatch {
        expected: u64,
        actual: u64,
        context: &'static str,
    },
    IoError(String),
}

impl fmt::Display for PrismError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PrismError::InvalidMagic => write!(f, "invalid PRISM magic header"),
            PrismError::UnsupportedVersion(v) => write!(f, "unsupported PRISM version: {}", v),
            PrismError::TruncatedInput(ctx) => write!(f, "truncated input while reading {}", ctx),
            PrismError::CorruptStream(ctx) => write!(f, "corrupt compressed stream: {}", ctx),
            PrismError::ChecksumMismatch {
                expected,
                actual,
                context,
            } => write!(
                f,
                "checksum mismatch in {}: expected {:#018x}, got {:#018x}",
                context, expected, actual
            ),
            PrismError::IoError(msg) => write!(f, "I/O error: {}", msg),
        }
    }
}

impl std::error::Error for PrismError {}

impl From<std::io::Error> for PrismError {
    fn from(e: std::io::Error) -> Self {
        PrismError::IoError(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, PrismError>;

/// Precomputed IEEE 802.3 CRC32 lookup table (polynomial 0xEDB88320).
const fn make_crc32_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0u32;
    while i < 256 {
        let mut c = i;
        let mut j = 0;
        while j < 8 {
            if (c & 1) != 0 {
                c = 0xEDB8_8320u32 ^ (c >> 1);
            } else {
                c >>= 1;
            }
            j += 1;
        }
        table[i as usize] = c;
        i += 1;
    }
    table
}

static CRC32_TABLE: [u32; 256] = make_crc32_table();

/// Computes standard IEEE CRC32 over `data`.
#[inline]
pub fn crc32(data: &[u8]) -> u32 {
    crc32_update(0, data)
}

/// Incrementally updates a CRC32 state.
#[inline]
pub fn crc32_update(prev: u32, data: &[u8]) -> u32 {
    let mut c = !prev;
    for &b in data {
        let idx = ((c ^ (b as u32)) & 0xFF) as usize;
        c = (c >> 8) ^ CRC32_TABLE[idx];
    }
    !c
}

/// Computes a fast, high-avalanche 64-bit integrity hash (WyHash/SplitMix-inspired streaming hash).
#[inline]
pub fn frame_hash64(data: &[u8]) -> u64 {
    let mut h: u64 = 0x9E37_79B9_7F4A_7C15u64 ^ (data.len() as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let chunks = data.chunks_exact(8);
    let rem = chunks.remainder();
    for ch in chunks {
        let v = u64::from_le_bytes([
            ch[0], ch[1], ch[2], ch[3], ch[4], ch[5], ch[6], ch[7],
        ]);
        h ^= v.wrapping_mul(0x94D0_49BB_1331_11EB);
        h = h.rotate_left(27).wrapping_mul(0xD6E8_FEB8_6659_FD93);
        h ^= h >> 32;
    }
    if !rem.is_empty() {
        let mut tail = 0u64;
        for (i, &b) in rem.iter().enumerate() {
            tail |= (b as u64) << (i * 8);
        }
        h ^= tail.wrapping_mul(0x94D0_49BB_1331_11EB);
        h = h.rotate_left(31).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    }
    // Final avalanche mix
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    h
}

/// Writes an unsigned LEB128 varint (`u64`) to `out`.
#[inline]
pub fn write_varint(mut v: u64, out: &mut Vec<u8>) {
    while v >= 0x80 {
        out.push(((v as u8) & 0x7F) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

/// Reads an unsigned LEB128 varint (`u64`) from `data[*pos..]`, advancing `*pos`.
#[inline]
pub fn read_varint(data: &[u8], pos: &mut usize) -> Result<u64> {
    let mut result: u64 = 0;
    let mut shift: u32 = 0;
    loop {
        if *pos >= data.len() {
            return Err(PrismError::TruncatedInput("varint"));
        }
        let b = data[*pos];
        *pos += 1;
        if shift >= 64 {
            return Err(PrismError::CorruptStream("varint overflow"));
        }
        let low = (b & 0x7F) as u64;
        if shift == 63 && low > 1 {
            return Err(PrismError::CorruptStream("varint u64 overflow"));
        }
        result |= low << shift;
        if (b & 0x80) == 0 {
            return Ok(result);
        }
        shift += 7;
    }
}

/// ZigZag encodes a signed 64-bit integer into unsigned space (`0 -> 0, -1 -> 1, 1 -> 2, -2 -> 3, ...`).
#[inline]
pub fn zigzag_encode(v: i64) -> u64 {
    ((v << 1) ^ (v >> 63)) as u64
}

/// ZigZag decodes an unsigned 64-bit integer back into signed space.
#[inline]
pub fn zigzag_decode(u: u64) -> i64 {
    ((u >> 1) as i64) ^ -((u & 1) as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_crc32_known_vector() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0x0000_0000);
    }

    #[test]
    fn test_varint_and_zigzag_roundtrip() {
        let vals = [
            0i64,
            1,
            -1,
            2,
            -2,
            127,
            -128,
            32767,
            -32768,
            1_000_000_000,
            -1_000_000_000,
            i64::MAX,
            i64::MIN,
        ];
        let mut buf = Vec::new();
        for &v in &vals {
            write_varint(zigzag_encode(v), &mut buf);
        }
        let mut pos = 0;
        for &v in &vals {
            let u = read_varint(&buf, &mut pos).unwrap();
            assert_eq!(zigzag_decode(u), v);
        }
        assert_eq!(pos, buf.len());
    }
}
