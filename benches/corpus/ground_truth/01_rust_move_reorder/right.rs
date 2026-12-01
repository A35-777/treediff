pub fn checksum(data: &[u8]) -> u32 {
    let mut acc: u32 = 0;
    for &b in data {
        acc = acc.wrapping_add(b as u32);
    }
    acc
}

pub fn validate(data: &[u8]) -> bool {
    parse_header(data).is_some() && checksum(data) > 0
}

pub fn parse_header(buf: &[u8]) -> Option<u32> {
    if buf.len() < 4 {
        return None;
    }
    let val = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
    Some(val ^ 0xA5A5)
}
