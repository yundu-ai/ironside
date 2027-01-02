#![allow(dead_code)]
//! Zero-dependency RFC 8032 Ed25519 signing and strict verification.
//!
//! Enforces canonical field encodings (`y < p`, rejects `x == 0 && sign == 1`),
//! canonical scalar bounds (`S < L`), and small-order subgroup rejection to block
//! signature malleability.

mod field;

use std::sync::OnceLock;

pub(crate) mod hash;

use field::Fe;
use hash::{Sha512, constant_time_eq, sha512};

/// Curve25519 prime subgroup order `L = 2^252 + 27742317777372353535851937790883648493`.
const ORDER_L_BYTES: [u8; 32] = [
    0xed, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9, 0xde, 0x14,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10,
];

const ORDER_L_WORDS: [u64; 4] = [
    0x5812_631a_5cf5_d3ed,
    0x14de_f9de_a2f7_9cd6,
    0x0000_0000_0000_0000,
    0x1000_0000_0000_0000,
];

/// Extended twisted Edwards coordinates `(X : Y : Z : T)` with `x = X/Z`, `y = Y/Z`, `xy = T/Z`.
#[derive(Debug, Clone, Copy)]
struct ExtPoint {
    x: Fe,
    y: Fe,
    z: Fe,
    t: Fe,
}

struct CurveConstants {
    d: Fe,
    d2: Fe,
    sqrt_m1: Fe,
    basepoint: ExtPoint,
}

fn curve_constants() -> &'static CurveConstants {
    static CONSTS: OnceLock<CurveConstants> = OnceLock::new();
    CONSTS.get_or_init(|| {
        let d = Fe::from_u64(121_665)
            .neg()
            .mul(Fe::from_u64(121_666).invert());
        let d2 = d.add(d);

        // sqrt(-1) = 2^((p - 1) / 4) mod p
        let mut exp = [0xffu8; 32];
        exp[0] = 0xfb;
        exp[31] = 0x1f;
        let sqrt_m1 = Fe::from_u64(2).pow_le(&exp);

        // RFC 8032 basepoint B has y = 4 / 5 mod p and positive (even) x.
        let by = Fe::from_u64(4).mul(Fe::from_u64(5).invert());
        let by2 = by.square();
        let u = by2.sub(Fe::one());
        let v = d.mul(by2).add(Fe::one());
        let v3 = v.square().mul(v);
        let v7 = v3.square().mul(v);
        let mut bx = u.mul(v3).mul(u.mul(v7).pow_p_minus_5_div_8());
        if !v.mul(bx.square()).eq_ct(u) {
            bx = bx.mul(sqrt_m1);
        }
        if bx.is_negative() == 1 {
            bx = bx.neg();
        }
        let basepoint = ExtPoint {
            x: bx,
            y: by,
            z: Fe::one(),
            t: bx.mul(by),
        };
        CurveConstants {
            d,
            d2,
            sqrt_m1,
            basepoint,
        }
    })
}

impl ExtPoint {
    const fn identity() -> Self {
        Self {
            x: Fe::zero(),
            y: Fe::one(),
            z: Fe::one(),
            t: Fe::zero(),
        }
    }

    fn add(self, other: Self) -> Self {
        let d2 = curve_constants().d2;
        let a = self.y.sub(self.x).mul(other.y.sub(other.x));
        let b = self.y.add(self.x).mul(other.y.add(other.x));
        let c = self.t.mul(d2).mul(other.t);
        let zz = self.z.mul(other.z);
        let d = zz.add(zz);
        let e = b.sub(a);
        let f = d.sub(c);
        let g = d.add(c);
        let h = b.add(a);
        Self {
            x: e.mul(f),
            y: g.mul(h),
            z: f.mul(g),
            t: e.mul(h),
        }
    }

    fn double(self) -> Self {
        self.add(self)
    }

    fn ct_select(a: Self, b: Self, choice: u8) -> Self {
        Self {
            x: Fe::ct_select(a.x, b.x, choice),
            y: Fe::ct_select(a.y, b.y, choice),
            z: Fe::ct_select(a.z, b.z, choice),
            t: Fe::ct_select(a.t, b.t, choice),
        }
    }

    fn scalar_mul(self, scalar: &[u8; 32]) -> Self {
        let mut acc = Self::identity();
        let mut base = self;
        for &byte in scalar {
            for bit in 0..8 {
                let sum = acc.add(base);
                acc = Self::ct_select(acc, sum, (byte >> bit) & 1);
                base = base.double();
            }
        }
        acc
    }

    fn to_bytes(self) -> [u8; 32] {
        let inv_z = self.z.invert();
        let x = self.x.mul(inv_z);
        let y = self.y.mul(inv_z);
        let mut out = y.to_bytes();
        out[31] |= x.is_negative() << 7;
        out
    }

    fn from_bytes_strict(bytes: &[u8; 32]) -> Option<Self> {
        let consts = curve_constants();
        let sign = (bytes[31] >> 7) & 1;
        let y = Fe::from_bytes_255_strict(bytes)?;
        let y2 = y.square();
        let u = y2.sub(Fe::one());
        let v = consts.d.mul(y2).add(Fe::one());
        let v3 = v.square().mul(v);
        let v7 = v3.square().mul(v);
        let mut x = u.mul(v3).mul(u.mul(v7).pow_p_minus_5_div_8());

        let vx2 = v.mul(x.square());
        if !vx2.eq_ct(u) {
            if vx2.eq_ct(u.neg()) {
                x = x.mul(consts.sqrt_m1);
            } else {
                return None;
            }
        }

        // RFC 8032 §5.1.3: reject non-canonical encoding of x = 0 with sign bit 1.
        if x.is_zero() && sign == 1 {
            return None;
        }
        if x.is_negative() != sign {
            x = x.neg();
        }
        Some(Self {
            x,
            y,
            z: Fe::one(),
            t: x.mul(y),
        })
    }

    fn is_identity(self) -> bool {
        self.x.is_zero() && self.y.eq_ct(self.z)
    }

    fn is_small_order(self) -> bool {
        // Curve cofactor is 8; every small-order point satisfies 8 * P == O.
        self.double().double().double().is_identity()
    }
}

fn scalar_is_canonical(s: &[u8; 32]) -> bool {
    for i in (0..32).rev() {
        if s[i] < ORDER_L_BYTES[i] {
            return true;
        }
        if s[i] > ORDER_L_BYTES[i] {
            return false;
        }
    }
    false
}

fn words_ge(a: &[u64; 4], b: &[u64; 4]) -> bool {
    for i in (0..4).rev() {
        if a[i] > b[i] {
            return true;
        }
        if a[i] < b[i] {
            return false;
        }
    }
    true
}

fn words_sub_assign(a: &mut [u64; 4], b: &[u64; 4]) {
    let mut borrow = 0u64;
    for i in 0..4 {
        let (d1, b1) = a[i].overflowing_sub(b[i]);
        let (d2, b2) = d1.overflowing_sub(borrow);
        a[i] = d2;
        borrow = u64::from(b1) + u64::from(b2);
    }
}

fn scalar_reduce_le(bytes: &[u8]) -> [u8; 32] {
    let mut rem = [0u64; 4];
    for &byte in bytes.iter().rev() {
        for bit in (0..8).rev() {
            let mut carry = u64::from((byte >> bit) & 1);
            for word in &mut rem {
                let next_carry = *word >> 63;
                *word = (*word << 1) | carry;
                carry = next_carry;
            }
            if words_ge(&rem, &ORDER_L_WORDS) {
                words_sub_assign(&mut rem, &ORDER_L_WORDS);
            }
        }
    }
    let mut out = [0u8; 32];
    for (i, word) in rem.iter().enumerate() {
        out[i * 8..i * 8 + 8].copy_from_slice(&word.to_le_bytes());
    }
    out
}

fn scalar_mul_add(a: &[u8; 32], b: &[u8; 32], c: &[u8; 32]) -> [u8; 32] {
    let mut aw = [0u64; 4];
    let mut bw = [0u64; 4];
    let mut cw = [0u64; 4];
    for i in 0..4 {
        aw[i] = u64::from_le_bytes(a[i * 8..i * 8 + 8].try_into().unwrap_or([0; 8]));
        bw[i] = u64::from_le_bytes(b[i * 8..i * 8 + 8].try_into().unwrap_or([0; 8]));
        cw[i] = u64::from_le_bytes(c[i * 8..i * 8 + 8].try_into().unwrap_or([0; 8]));
    }

    let mut prod = [0u64; 9];
    for i in 0..4 {
        let mut carry = 0u128;
        for j in 0..4 {
            let acc = u128::from(prod[i + j]) + u128::from(aw[i]) * u128::from(bw[j]) + carry;
            prod[i + j] = acc as u64;
            carry = acc >> 64;
        }
        prod[i + 4] = (u128::from(prod[i + 4]) + carry) as u64;
    }

    let mut carry = 0u128;
    for i in 0..4 {
        let acc = u128::from(prod[i]) + u128::from(cw[i]) + carry;
        prod[i] = acc as u64;
        carry = acc >> 64;
    }
    for slot in &mut prod[4..] {
        let acc = u128::from(*slot) + carry;
        *slot = acc as u64;
        carry = acc >> 64;
    }

    let mut raw = [0u8; 72];
    for (i, word) in prod.iter().enumerate() {
        raw[i * 8..i * 8 + 8].copy_from_slice(&word.to_le_bytes());
    }
    scalar_reduce_le(&raw)
}

fn clamp_scalar(hash_prefix: &[u8]) -> [u8; 32] {
    let mut scalar = [0u8; 32];
    scalar.copy_from_slice(&hash_prefix[..32]);
    scalar[0] &= 248;
    scalar[31] &= 127;
    scalar[31] |= 64;
    scalar
}

/// Derives the 32-byte RFC 8032 Ed25519 public key from a 32-byte private seed.
pub fn ed25519_public_key_from_seed(seed: &[u8; 32]) -> [u8; 32] {
    let h = sha512(seed);
    let a = clamp_scalar(&h);
    curve_constants().basepoint.scalar_mul(&a).to_bytes()
}

/// Signs `message` with a 32-byte private `seed` using RFC 8032 Ed25519.
pub fn ed25519_sign(seed: &[u8; 32], message: &[u8]) -> [u8; 64] {
    let h = sha512(seed);
    let a = clamp_scalar(&h);
    let prefix = &h[32..64];
    let base = curve_constants().basepoint;
    let public_key = base.scalar_mul(&a).to_bytes();

    let mut r_hasher = Sha512::new();
    r_hasher.update(prefix);
    r_hasher.update(message);
    let r = scalar_reduce_le(&r_hasher.finalize());
    let r_bytes = base.scalar_mul(&r).to_bytes();

    let mut k_hasher = Sha512::new();
    k_hasher.update(&r_bytes);
    k_hasher.update(&public_key);
    k_hasher.update(message);
    let k = scalar_reduce_le(&k_hasher.finalize());

    let s = scalar_mul_add(&k, &a, &r);
    let mut sig = [0u8; 64];
    sig[..32].copy_from_slice(&r_bytes);
    sig[32..].copy_from_slice(&s);
    sig
}

/// Verifies an RFC 8032 Ed25519 signature with strict canonical encoding and small-order checks.
pub fn ed25519_verify(public_key: &[u8; 32], message: &[u8], signature: &[u8; 64]) -> bool {
    let Ok(r_bytes): Result<[u8; 32], _> = signature[..32].try_into() else {
        return false;
    };
    let Ok(s_bytes): Result<[u8; 32], _> = signature[32..].try_into() else {
        return false;
    };

    if !scalar_is_canonical(&s_bytes) {
        return false;
    }
    let Some(a_point) = ExtPoint::from_bytes_strict(public_key) else {
        return false;
    };
    if a_point.is_small_order() {
        return false;
    }
    let Some(r_point) = ExtPoint::from_bytes_strict(&r_bytes) else {
        return false;
    };
    if r_point.is_small_order() {
        return false;
    }

    let mut k_hasher = Sha512::new();
    k_hasher.update(&r_bytes);
    k_hasher.update(public_key);
    k_hasher.update(message);
    let k = scalar_reduce_le(&k_hasher.finalize());

    let lhs = curve_constants().basepoint.scalar_mul(&s_bytes);
    let rhs = r_point.add(a_point.scalar_mul(&k));
    constant_time_eq(&lhs.to_bytes(), &rhs.to_bytes())
}
