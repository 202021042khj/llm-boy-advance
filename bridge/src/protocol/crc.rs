//! CRC-16/CCITT-FALSE: poly 0x1021, init 0xFFFF, refin/refout false, xorout 0.
//! Hand-written table (built at compile time); same table as rom/src/link/crc16.c.

const fn make_table() -> [u16; 256] {
    let mut t = [0u16; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = (i as u16) << 8;
        let mut b = 0;
        while b < 8 {
            c = if c & 0x8000 != 0 { (c << 1) ^ 0x1021 } else { c << 1 };
            b += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}

static TABLE: [u16; 256] = make_table();

pub fn crc16_update(mut crc: u16, data: &[u8]) -> u16 {
    for &b in data {
        crc = (crc << 8) ^ TABLE[(((crc >> 8) as u8) ^ b) as usize];
    }
    crc
}

pub fn crc16(data: &[u8]) -> u16 {
    crc16_update(super::consts::CRC_INIT, data)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn check_value() {
        assert_eq!(crc16(b"123456789"), 0x29B1);
        assert_eq!(crc16(b"123456789"), super::super::consts::CRC_CHECK);
    }
    #[test]
    fn incremental_and_empty() {
        let a = crc16_update(0xFFFF, b"1234");
        assert_eq!(crc16_update(a, b"56789"), 0x29B1);
        assert_eq!(crc16(b""), 0xFFFF);
        assert_eq!(TABLE[1], 0x1021);
    }
}
