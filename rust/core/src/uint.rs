//! A minimal unsigned 256-bit integer: enough to read amounts from RLP and ABI,
//! multiply gas by a price with overflow checks and print exact decimals.
//! No floats anywhere.

/// Little-endian 64-bit limbs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct U256(pub [u64; 4]);

impl U256 {
    pub const ZERO: U256 = U256([0; 4]);
    pub const MAX: U256 = U256([u64::MAX; 4]);

    pub fn from_u64(v: u64) -> Self {
        U256([v, 0, 0, 0])
    }

    /// Big-endian bytes, at most 32 of them. Leading zeros are allowed here;
    /// callers that need canonical encodings check that themselves.
    pub fn from_be_slice(b: &[u8]) -> Option<Self> {
        if b.len() > 32 {
            return None;
        }
        let mut buf = [0u8; 32];
        buf[32 - b.len()..].copy_from_slice(b);
        let mut limbs = [0u64; 4];
        for (i, limb) in limbs.iter_mut().enumerate() {
            let start = 32 - (i + 1) * 8;
            let mut w = [0u8; 8];
            w.copy_from_slice(&buf[start..start + 8]);
            *limb = u64::from_be_bytes(w);
        }
        Some(U256(limbs))
    }

    pub fn to_be_bytes(&self) -> [u8; 32] {
        let mut out = [0u8; 32];
        for (i, limb) in self.0.iter().enumerate() {
            let start = 32 - (i + 1) * 8;
            out[start..start + 8].copy_from_slice(&limb.to_be_bytes());
        }
        out
    }

    pub fn is_zero(&self) -> bool {
        self.0 == [0; 4]
    }

    /// True when the top bit is set, i.e. value >= 2^255.
    pub fn top_bit(&self) -> bool {
        self.0[3] >> 63 == 1
    }

    pub fn checked_add(&self, other: &U256) -> Option<U256> {
        let mut out = [0u64; 4];
        let mut carry = false;
        for (i, o) in out.iter_mut().enumerate() {
            let (a, c1) = self.0[i].overflowing_add(other.0[i]);
            let (b, c2) = a.overflowing_add(carry as u64);
            *o = b;
            carry = c1 || c2;
        }
        (!carry).then_some(U256(out))
    }

    pub fn checked_mul(&self, other: &U256) -> Option<U256> {
        let mut out = [0u128; 8];
        for i in 0..4 {
            let mut carry: u128 = 0;
            for j in 0..4 {
                let cur = out[i + j] + (self.0[i] as u128) * (other.0[j] as u128) + carry;
                out[i + j] = cur & 0xffff_ffff_ffff_ffff;
                carry = cur >> 64;
            }
            out[i + 4] += carry;
        }
        if out[4..].iter().any(|&x| x != 0) {
            return None;
        }
        Some(U256([
            out[0] as u64,
            out[1] as u64,
            out[2] as u64,
            out[3] as u64,
        ]))
    }

    /// Divide in place by a small divisor, returning the remainder.
    fn div_rem_small(&mut self, d: u64) -> u64 {
        let mut rem: u128 = 0;
        for limb in self.0.iter_mut().rev() {
            let cur = (rem << 64) | (*limb as u128);
            *limb = (cur / d as u128) as u64;
            rem = cur % d as u128;
        }
        rem as u64
    }

    /// Exact decimal representation.
    pub fn to_dec_string(&self) -> String {
        if self.is_zero() {
            return "0".into();
        }
        let mut n = *self;
        let mut digits = Vec::with_capacity(78);
        while !n.is_zero() {
            digits.push(b'0' + n.div_rem_small(10) as u8);
        }
        digits.reverse();
        String::from_utf8(digits).unwrap_or_default()
    }

    /// Exact decimal with `decimals` fractional digits, trailing zeros of the
    /// fraction removed ("1.5", "0.000000000000000001", "100").
    pub fn format_units(&self, decimals: u8) -> String {
        let s = self.to_dec_string();
        let d = decimals as usize;
        if d == 0 {
            return s;
        }
        let padded = if s.len() <= d {
            format!("{}{}", "0".repeat(d + 1 - s.len()), s)
        } else {
            s
        };
        let (int, frac) = padded.split_at(padded.len() - d);
        let frac = frac.trim_end_matches('0');
        if frac.is_empty() {
            int.to_string()
        } else {
            format!("{int}.{frac}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_and_units() {
        assert_eq!(U256::ZERO.to_dec_string(), "0");
        assert_eq!(
            U256::MAX.to_dec_string(),
            "115792089237316195423570985008687907853269984665640564039457584007913129639935"
        );
        let one_and_half = U256::from_u64(1_500_000_000_000_000_000);
        assert_eq!(one_and_half.format_units(18), "1.5");
        assert_eq!(U256::from_u64(1).format_units(18), "0.000000000000000001");
        assert_eq!(U256::from_u64(100).format_units(0), "100");
        assert_eq!(U256::from_u64(0).format_units(18), "0");
        assert_eq!(U256::from_u64(2_000_000).format_units(6), "2");
    }

    #[test]
    fn mul_overflow() {
        let a = U256::from_be_slice(&[0xff; 16]).unwrap();
        assert!(a.checked_mul(&a).is_some());
        let b = U256::from_be_slice(&[0x01; 17]).unwrap();
        assert!(b.checked_mul(&b).is_none());
        assert_eq!(
            U256::from_u64(21000).checked_mul(&U256::from_u64(3_000_000_000)),
            Some(U256::from_u64(63_000_000_000_000))
        );
    }

    #[test]
    fn add_overflow() {
        assert_eq!(
            U256::from_u64(u64::MAX).checked_add(&U256::from_u64(1)),
            Some(U256([0, 1, 0, 0]))
        );
        assert!(U256::MAX.checked_add(&U256::from_u64(1)).is_none());
    }

    #[test]
    fn from_bytes() {
        assert!(U256::from_be_slice(&[0u8; 33]).is_none());
        let v = U256::from_be_slice(&[0x80; 32]).unwrap();
        assert!(v.top_bit());
        assert_eq!(U256::from_be_slice(&[1, 0]).unwrap(), U256::from_u64(256));
    }
}
