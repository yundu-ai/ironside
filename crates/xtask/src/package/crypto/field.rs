#![allow(dead_code)]
//! Prime field GF(2^255 - 19) arithmetic using five 51-bit limbs.

use super::hash::constant_time_eq;

const MASK51: u64 = (1u64 << 51) - 1;

/// Element of GF(2^255 - 19) stored in radix-2^51 representation.
#[derive(Debug, Clone, Copy)]
pub(super) struct Fe([u64; 5]);

impl Fe {
    pub(super) const fn zero() -> Self {
        Self([0, 0, 0, 0, 0])
    }

    pub(super) const fn one() -> Self {
        Self([1, 0, 0, 0, 0])
    }

    pub(super) const fn from_u64(v: u64) -> Self {
        Self([v & MASK51, v >> 51, 0, 0, 0])
    }

    fn reduce(mut l: [u64; 5]) -> Self {
        for _ in 0..2 {
            let c0 = l[0] >> 51;
            l[0] &= MASK51;
            l[1] += c0;
            let c1 = l[1] >> 51;
            l[1] &= MASK51;
            l[2] += c1;
            let c2 = l[2] >> 51;
            l[2] &= MASK51;
            l[3] += c2;
            let c3 = l[3] >> 51;
            l[3] &= MASK51;
            l[4] += c3;
            let c4 = l[4] >> 51;
            l[4] &= MASK51;
            l[0] += c4 * 19;
        }
        Self(l)
    }

    pub(super) fn add(self, rhs: Self) -> Self {
        Self::reduce([
            self.0[0] + rhs.0[0],
            self.0[1] + rhs.0[1],
            self.0[2] + rhs.0[2],
            self.0[3] + rhs.0[3],
            self.0[4] + rhs.0[4],
        ])
    }

    pub(super) fn sub(self, rhs: Self) -> Self {
        Self::reduce([
            self.0[0] + 2 * (MASK51 - 18) - rhs.0[0],
            self.0[1] + 2 * MASK51 - rhs.0[1],
            self.0[2] + 2 * MASK51 - rhs.0[2],
            self.0[3] + 2 * MASK51 - rhs.0[3],
            self.0[4] + 2 * MASK51 - rhs.0[4],
        ])
    }

    pub(super) fn neg(self) -> Self {
        Self::zero().sub(self)
    }

    pub(super) fn mul(self, rhs: Self) -> Self {
        let a = [
            u128::from(self.0[0]),
            u128::from(self.0[1]),
            u128::from(self.0[2]),
            u128::from(self.0[3]),
            u128::from(self.0[4]),
        ];
        let b = [
            u128::from(rhs.0[0]),
            u128::from(rhs.0[1]),
            u128::from(rhs.0[2]),
            u128::from(rhs.0[3]),
            u128::from(rhs.0[4]),
        ];
        let b1_19 = b[1] * 19;
        let b2_19 = b[2] * 19;
        let b3_19 = b[3] * 19;
        let b4_19 = b[4] * 19;

        let mut t0 = a[0] * b[0] + a[1] * b4_19 + a[2] * b3_19 + a[3] * b2_19 + a[4] * b1_19;
        let mut t1 = a[0] * b[1] + a[1] * b[0] + a[2] * b4_19 + a[3] * b3_19 + a[4] * b2_19;
        let mut t2 = a[0] * b[2] + a[1] * b[1] + a[2] * b[0] + a[3] * b4_19 + a[4] * b3_19;
        let mut t3 = a[0] * b[3] + a[1] * b[2] + a[2] * b[1] + a[3] * b[0] + a[4] * b4_19;
        let mut t4 = a[0] * b[4] + a[1] * b[3] + a[2] * b[2] + a[3] * b[1] + a[4] * b[0];

        let mask = u128::from(MASK51);
        let c0 = t0 >> 51;
        t0 &= mask;
        t1 += c0;
        let c1 = t1 >> 51;
        t1 &= mask;
        t2 += c1;
        let c2 = t2 >> 51;
        t2 &= mask;
        t3 += c2;
        let c3 = t3 >> 51;
        t3 &= mask;
        t4 += c3;
        let c4 = t4 >> 51;
        t4 &= mask;
        t0 += c4 * 19;
        let c0 = t0 >> 51;
        t0 &= mask;
        t1 += c0;

        Self::reduce([t0 as u64, t1 as u64, t2 as u64, t3 as u64, t4 as u64])
    }

    pub(super) fn square(self) -> Self {
        self.mul(self)
    }

    pub(super) fn pow_le(self, exp_le: &[u8; 32]) -> Self {
        let mut acc = Self::one();
        let mut base = self;
        for &byte in exp_le {
            for bit in 0..8 {
                if ((byte >> bit) & 1) == 1 {
                    acc = acc.mul(base);
                }
                base = base.square();
            }
        }
        acc
    }

    pub(super) fn invert(self) -> Self {
        // p - 2 = 2^255 - 21
        let mut exp = [0xffu8; 32];
        exp[0] = 0xeb;
        exp[31] = 0x7f;
        self.pow_le(&exp)
    }

    pub(super) fn pow_p_minus_5_div_8(self) -> Self {
        // (p - 5) / 8 = 2^252 - 3
        let mut exp = [0xffu8; 32];
        exp[0] = 0xfd;
        exp[31] = 0x0f;
        self.pow_le(&exp)
    }

    pub(super) fn to_bytes(self) -> [u8; 32] {
        let mut l = Self::reduce(self.0).0;
        let q = (l[0] + 19) >> 51;
        let q = (l[1] + q) >> 51;
        let q = (l[2] + q) >> 51;
        let q = (l[3] + q) >> 51;
        let q = (l[4] + q) >> 51;

        l[0] += 19 * q;
        let c0 = l[0] >> 51;
        l[0] &= MASK51;
        l[1] += c0;
        let c1 = l[1] >> 51;
        l[1] &= MASK51;
        l[2] += c1;
        let c2 = l[2] >> 51;
        l[2] &= MASK51;
        l[3] += c2;
        let c3 = l[3] >> 51;
        l[3] &= MASK51;
        l[4] = (l[4] + c3) & MASK51;

        let w0 = l[0] | (l[1] << 51);
        let w1 = (l[1] >> 13) | (l[2] << 38);
        let w2 = (l[2] >> 26) | (l[3] << 25);
        let w3 = (l[3] >> 39) | (l[4] << 12);

        let mut out = [0u8; 32];
        out[0..8].copy_from_slice(&w0.to_le_bytes());
        out[8..16].copy_from_slice(&w1.to_le_bytes());
        out[16..24].copy_from_slice(&w2.to_le_bytes());
        out[24..32].copy_from_slice(&w3.to_le_bytes());
        out
    }

    pub(super) fn from_bytes_255_strict(bytes: &[u8; 32]) -> Option<Self> {
        let w0 = u64::from_le_bytes(bytes[0..8].try_into().ok()?);
        let w1 = u64::from_le_bytes(bytes[8..16].try_into().ok()?);
        let w2 = u64::from_le_bytes(bytes[16..24].try_into().ok()?);
        let w3 = u64::from_le_bytes(bytes[24..32].try_into().ok()?) & !(1u64 << 63);

        let l0 = w0 & MASK51;
        let l1 = ((w0 >> 51) | (w1 << 13)) & MASK51;
        let l2 = ((w1 >> 38) | (w2 << 26)) & MASK51;
        let l3 = ((w2 >> 25) | (w3 << 39)) & MASK51;
        let l4 = (w3 >> 12) & MASK51;

        if l1 == MASK51 && l2 == MASK51 && l3 == MASK51 && l4 == MASK51 && l0 >= MASK51 - 18 {
            return None;
        }
        Some(Self([l0, l1, l2, l3, l4]))
    }

    pub(super) fn eq_ct(self, other: Self) -> bool {
        constant_time_eq(&self.to_bytes(), &other.to_bytes())
    }

    pub(super) fn is_zero(self) -> bool {
        constant_time_eq(&self.to_bytes(), &[0u8; 32])
    }

    pub(super) fn is_negative(self) -> u8 {
        self.to_bytes()[0] & 1
    }

    pub(super) fn ct_select(a: Self, b: Self, choice: u8) -> Self {
        let mask = 0u64.wrapping_sub(u64::from(choice & 1));
        Self([
            a.0[0] ^ (mask & (a.0[0] ^ b.0[0])),
            a.0[1] ^ (mask & (a.0[1] ^ b.0[1])),
            a.0[2] ^ (mask & (a.0[2] ^ b.0[2])),
            a.0[3] ^ (mask & (a.0[3] ^ b.0[3])),
            a.0[4] ^ (mask & (a.0[4] ^ b.0[4])),
        ])
    }
}
