//! 파일·버퍼의 바이트를 읽는 도우미 (리틀 엔디언 정수, UTF-16LE 글). 범위를 넘으면 패닉하니 길이는 부르는 쪽에서 확인한다

/// at 위치의 리틀 엔디언 u16
pub fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

/// at 위치의 리틀 엔디언 u32
pub fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// at 위치의 리틀 엔디언 u64
pub fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

/// UTF-16LE 바이트를 글로 (짝이 안 맞는 끝 바이트는 버리고, 잘못된 글자는 �로)
pub fn utf16le_lossy(b: &[u8]) -> String {
    let units: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_little_endian_and_utf16() {
        let b = [0x34, 0x12, 0x78, 0x56, 0, 0, 0, 0x80];
        assert_eq!(u16_at(&b, 0), 0x1234);
        assert_eq!(u32_at(&b, 0), 0x5678_1234);
        assert_eq!(u64_at(&b, 0), 0x8000_0000_5678_1234);
        // "가A" + 짝 없는 바이트
        assert_eq!(utf16le_lossy(&[0x00, 0xAC, 0x41, 0x00, 0x42]), "가A");
    }
}
