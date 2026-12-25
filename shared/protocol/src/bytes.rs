pub(crate) fn read_u16(bytes: &[u8], start: usize) -> u16 {
    let mut number = [0; 2];
    number.copy_from_slice(&bytes[start..start + 2]);
    u16::from_le_bytes(number)
}

pub(crate) fn read_u32(bytes: &[u8], start: usize) -> u32 {
    let mut number = [0; 4];
    number.copy_from_slice(&bytes[start..start + 4]);
    u32::from_le_bytes(number)
}

pub(crate) fn read_u64(bytes: &[u8], start: usize) -> u64 {
    let mut number = [0; 8];
    number.copy_from_slice(&bytes[start..start + 8]);
    u64::from_le_bytes(number)
}

pub(crate) fn read_f32(bytes: &[u8], start: usize) -> f32 {
    let mut number = [0; 4];
    number.copy_from_slice(&bytes[start..start + 4]);
    f32::from_le_bytes(number)
}
