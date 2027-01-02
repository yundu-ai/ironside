//! Zero-dependency ISO/IEC 18004 QR Code encoder (Byte mode, ECC Level L, Versions 1–8)
//! with Unicode half-block terminal rendering.

mod codec;

#[cfg(test)]
pub(crate) use codec::{
    compute_format_bits, compute_version_bits, rs_compute_remainder, rs_generator_poly,
};

use codec::{
    VersionSpec, build_interleaved_codewords, compute_format_bits as format_bits,
    compute_version_bits as version_bits, encode_byte_data_codewords, select_version,
};

/// Encoded ISO/IEC 18004 QR Code matrix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrCode {
    version: u8,
    size: usize,
    #[cfg(test)]
    mask: u8,
    /// Row-major `size * size` dark-module matrix (`true` = dark, `false` = light).
    modules: Vec<bool>,
}

impl QrCode {
    /// Encodes `payload` in Byte mode with ECC Level L (auto-selecting Version 1–8).
    pub fn encode(payload: &[u8]) -> Result<Self, String> {
        let spec = select_version(payload.len())?;
        let data_cw = encode_byte_data_codewords(payload, spec.data_codewords);
        let interleaved = build_interleaved_codewords(&data_cw, spec);
        let size = usize::from(spec.version) * 4 + 17;

        let mut base = vec![false; size * size];
        let mut is_func = vec![false; size * size];
        draw_function_patterns(spec, size, &mut base, &mut is_func);
        place_codewords(&interleaved, size, &mut base, &is_func);

        let mut best_mask = 0u8;
        let mut best_penalty = u32::MAX;
        let mut best_modules = base.clone();

        for mask in 0u8..8 {
            let mut candidate = base.clone();
            apply_mask(&mut candidate, &is_func, size, mask);
            draw_format_bits(&mut candidate, size, mask);
            let penalty = evaluate_penalty(&candidate, size);
            if penalty < best_penalty {
                best_penalty = penalty;
                best_mask = mask;
                best_modules = candidate;
            }
        }

        let _ = best_mask;
        Ok(Self {
            version: spec.version,
            size,
            #[cfg(test)]
            mask: best_mask,
            modules: best_modules,
        })
    }

    pub fn version(&self) -> u8 {
        self.version
    }

    #[cfg(test)]
    pub fn size(&self) -> usize {
        self.size
    }

    /// Returns whether the module at `(x, y)` is dark (`true`) or light (`false`).
    pub fn get(&self, x: usize, y: usize) -> bool {
        self.modules[y * self.size + x]
    }

    /// Exports the boolean module matrix as row-major `Vec<Vec<bool>>`.
    #[cfg(test)]
    pub fn to_matrix(&self) -> Vec<Vec<bool>> {
        self.modules
            .chunks_exact(self.size)
            .map(|row| row.to_vec())
            .collect()
    }

    /// Renders the QR Code using Unicode half-block characters (`▀`, `▄`, `█`, ` `)
    /// with a 2-module quiet zone so two vertical modules fit into one terminal line.
    pub fn render_terminal(&self) -> String {
        const QUIET: usize = 2;
        let total = self.size + QUIET * 2;
        let is_dark = |x: usize, y: usize| -> bool {
            if x < QUIET || y < QUIET || x >= self.size + QUIET || y >= self.size + QUIET {
                false
            } else {
                self.get(x - QUIET, y - QUIET)
            }
        };

        let mut out = String::with_capacity((total + 1) * total.div_ceil(2));
        let mut y = 0;
        while y < total {
            for x in 0..total {
                let top = is_dark(x, y);
                let bottom = y + 1 < total && is_dark(x, y + 1);
                let ch = match (top, bottom) {
                    (true, true) => '█',
                    (true, false) => '▀',
                    (false, true) => '▄',
                    (false, false) => ' ',
                };
                out.push(ch);
            }
            out.push('\n');
            y += 2;
        }
        out
    }

    /// Verifies format info, unmasks data modules, checks Reed-Solomon syndromes for every block,
    /// and recovers the original Byte-mode payload directly from the final matrix.
    #[cfg(test)]
    pub fn verify_and_decode_payload(&self) -> Result<Vec<u8>, String> {
        let spec = codec::VERSION_SPECS
            .iter()
            .copied()
            .find(|s| s.version == self.version)
            .ok_or_else(|| format!("unsupported QR version {}", self.version))?;

        let (fmt1, fmt2) = read_format_copies(&self.modules, self.size);
        if fmt1 != fmt2 {
            return Err(format!("format info mismatch: {fmt1:#06x} vs {fmt2:#06x}"));
        }
        let expected_fmt = format_bits(self.mask);
        if fmt1 != expected_fmt {
            return Err(format!(
                "format info {fmt1:#06x} != expected {expected_fmt:#06x}"
            ));
        }

        let mut dummy = vec![false; self.size * self.size];
        let mut is_func = vec![false; self.size * self.size];
        draw_function_patterns(spec, self.size, &mut dummy, &mut is_func);

        let mut unmasked = self.modules.clone();
        apply_mask(&mut unmasked, &is_func, self.size, self.mask);

        let total_cw = spec.data_codewords + spec.ecc_per_block * spec.blocks;
        let interleaved = read_codewords(&unmasked, &is_func, self.size, total_cw);
        let data_cw = codec::deinterleave_and_verify_rs(&interleaved, spec)?;
        codec::decode_byte_data_codewords(&data_cw)
    }
}

fn set_func(
    modules: &mut [bool],
    is_func: &mut [bool],
    size: usize,
    x: usize,
    y: usize,
    dark: bool,
) {
    let idx = y * size + x;
    modules[idx] = dark;
    is_func[idx] = true;
}

fn draw_function_patterns(
    spec: VersionSpec,
    size: usize,
    modules: &mut [bool],
    is_func: &mut [bool],
) {
    for i in 0..size {
        set_func(modules, is_func, size, 6, i, i % 2 == 0);
        set_func(modules, is_func, size, i, 6, i % 2 == 0);
    }
    draw_finder(modules, is_func, size, 3, 3);
    draw_finder(modules, is_func, size, size - 4, 3);
    draw_finder(modules, is_func, size, 3, size - 4);

    let centers = spec.alignment_centers;
    let last = centers.len().saturating_sub(1);
    for (iy, &cy) in centers.iter().enumerate() {
        for (ix, &cx) in centers.iter().enumerate() {
            let overlaps =
                (ix == 0 && iy == 0) || (ix == 0 && iy == last) || (ix == last && iy == 0);
            if !overlaps {
                draw_alignment(modules, is_func, size, cx, cy);
            }
        }
    }

    for i in 0..=5 {
        set_func(modules, is_func, size, 8, i, false);
        set_func(modules, is_func, size, i, 8, false);
    }
    set_func(modules, is_func, size, 8, 7, false);
    set_func(modules, is_func, size, 8, 8, false);
    set_func(modules, is_func, size, 7, 8, false);
    for i in 0..8 {
        set_func(modules, is_func, size, size - 1 - i, 8, false);
    }
    for i in 0..7 {
        set_func(modules, is_func, size, 8, size - 7 + i, false);
    }
    set_func(modules, is_func, size, 8, size - 8, true);

    if spec.version >= 7 {
        let bits = version_bits(spec.version);
        for i in 0..18usize {
            let dark = ((bits >> i) & 1) != 0;
            let a = size - 11 + (i % 3);
            let b = i / 3;
            set_func(modules, is_func, size, a, b, dark);
            set_func(modules, is_func, size, b, a, dark);
        }
    }
}

fn draw_finder(modules: &mut [bool], is_func: &mut [bool], size: usize, cx: usize, cy: usize) {
    for dy in -4isize..=4 {
        for dx in -4isize..=4 {
            let x = cx as isize + dx;
            let y = cy as isize + dy;
            if x >= 0 && y >= 0 && (x as usize) < size && (y as usize) < size {
                let dist = dx.abs().max(dy.abs());
                let dark = dist != 2 && dist != 4;
                set_func(modules, is_func, size, x as usize, y as usize, dark);
            }
        }
    }
}

fn draw_alignment(modules: &mut [bool], is_func: &mut [bool], size: usize, cx: usize, cy: usize) {
    for dy in -2isize..=2 {
        for dx in -2isize..=2 {
            let dist = dx.abs().max(dy.abs());
            set_func(
                modules,
                is_func,
                size,
                (cx as isize + dx) as usize,
                (cy as isize + dy) as usize,
                dist != 1,
            );
        }
    }
}

fn draw_format_bits(modules: &mut [bool], size: usize, mask: u8) {
    let bits = format_bits(mask);
    let bit = |i: usize| ((bits >> i) & 1) != 0;

    for i in 0..=5 {
        modules[i * size + 8] = bit(i);
    }
    modules[7 * size + 8] = bit(6);
    modules[8 * size + 8] = bit(7);
    modules[8 * size + 7] = bit(8);
    for i in 9..15 {
        modules[8 * size + (14 - i)] = bit(i);
    }
    for i in 0..8 {
        modules[8 * size + (size - 1 - i)] = bit(i);
    }
    for i in 8..15 {
        modules[(size - 15 + i) * size + 8] = bit(i);
    }
    modules[(size - 8) * size + 8] = true;
}

#[cfg(test)]
fn read_format_copies(modules: &[bool], size: usize) -> (u16, u16) {
    let mut copy1 = 0u16;
    for i in 0..=5 {
        copy1 |= u16::from(modules[i * size + 8]) << i;
    }
    copy1 |= u16::from(modules[7 * size + 8]) << 6;
    copy1 |= u16::from(modules[8 * size + 8]) << 7;
    copy1 |= u16::from(modules[8 * size + 7]) << 8;
    for i in 9..15 {
        copy1 |= u16::from(modules[8 * size + (14 - i)]) << i;
    }

    let mut copy2 = 0u16;
    for i in 0..8 {
        copy2 |= u16::from(modules[8 * size + (size - 1 - i)]) << i;
    }
    for i in 8..15 {
        copy2 |= u16::from(modules[(size - 15 + i) * size + 8]) << i;
    }
    (copy1, copy2)
}

fn place_codewords(codewords: &[u8], size: usize, modules: &mut [bool], is_func: &[bool]) {
    let total_bits = codewords.len() * 8;
    let mut bit_idx = 0usize;
    let mut right = size as isize - 1;
    let mut upward = true;

    while right >= 1 {
        if right == 6 {
            right = 5;
        }
        for step in 0..size {
            let y = if upward { size - 1 - step } else { step };
            for dx in 0..2isize {
                let x = (right - dx) as usize;
                let idx = y * size + x;
                if !is_func[idx] {
                    let dark = if bit_idx < total_bits {
                        ((codewords[bit_idx / 8] >> (7 - (bit_idx % 8))) & 1) != 0
                    } else {
                        false
                    };
                    modules[idx] = dark;
                    bit_idx += 1;
                }
            }
        }
        upward = !upward;
        right -= 2;
    }
}

#[cfg(test)]
fn read_codewords(modules: &[bool], is_func: &[bool], size: usize, count: usize) -> Vec<u8> {
    let mut out = vec![0u8; count];
    let total_bits = count * 8;
    let mut bit_idx = 0usize;
    let mut right = size as isize - 1;
    let mut upward = true;

    while right >= 1 && bit_idx < total_bits {
        if right == 6 {
            right = 5;
        }
        for step in 0..size {
            let y = if upward { size - 1 - step } else { step };
            for dx in 0..2isize {
                let x = (right - dx) as usize;
                let idx = y * size + x;
                if !is_func[idx] && bit_idx < total_bits {
                    if modules[idx] {
                        out[bit_idx / 8] |= 1 << (7 - (bit_idx % 8));
                    }
                    bit_idx += 1;
                }
            }
        }
        upward = !upward;
        right -= 2;
    }
    out
}

fn apply_mask(modules: &mut [bool], is_func: &[bool], size: usize, mask: u8) {
    for y in 0..size {
        for x in 0..size {
            let idx = y * size + x;
            if is_func[idx] {
                continue;
            }
            let invert = match mask {
                0 => (y + x) % 2 == 0,
                1 => y % 2 == 0,
                2 => x % 3 == 0,
                3 => (y + x) % 3 == 0,
                4 => (y / 2 + x / 3) % 2 == 0,
                5 => (y * x) % 2 + (y * x) % 3 == 0,
                6 => ((y * x) % 2 + (y * x) % 3) % 2 == 0,
                7 => ((y + x) % 2 + (y * x) % 3) % 2 == 0,
                _ => false,
            };
            if invert {
                modules[idx] = !modules[idx];
            }
        }
    }
}

fn evaluate_penalty(modules: &[bool], size: usize) -> u32 {
    let mut penalty = 0u32;
    let at = |x: usize, y: usize| modules[y * size + x];

    for i in 0..size {
        penalty += line_run_penalty((0..size).map(|x| at(x, i)));
        penalty += line_run_penalty((0..size).map(|y| at(i, y)));
        penalty += finder_like_penalty((0..size).map(|x| at(x, i)));
        penalty += finder_like_penalty((0..size).map(|y| at(i, y)));
    }
    for y in 0..size - 1 {
        for x in 0..size - 1 {
            let c = at(x, y);
            if c == at(x + 1, y) && c == at(x, y + 1) && c == at(x + 1, y + 1) {
                penalty += 3;
            }
        }
    }
    let dark = modules.iter().filter(|&&m| m).count();
    let total = size * size;
    let k = (dark * 20).abs_diff(total * 10) / total;
    penalty + (k as u32) * 10
}

fn line_run_penalty(mut iter: impl Iterator<Item = bool>) -> u32 {
    let Some(mut prev) = iter.next() else {
        return 0;
    };
    let mut run = 1u32;
    let mut score = 0u32;
    for cur in iter {
        if cur == prev {
            run += 1;
        } else {
            if run >= 5 {
                score += 3 + (run - 5);
            }
            prev = cur;
            run = 1;
        }
    }
    if run >= 5 {
        score += 3 + (run - 5);
    }
    score
}

fn finder_like_penalty(iter: impl Iterator<Item = bool>) -> u32 {
    const PAT_A: u16 = 0b101_1101_0000;
    const PAT_B: u16 = 0b000_0101_1101;
    let mut window = 0u16;
    let mut seen = 0usize;
    let mut score = 0u32;
    for bit in iter {
        window = ((window << 1) | u16::from(bit)) & 0x7FF;
        seen += 1;
        if seen >= 11 && (window == PAT_A || window == PAT_B) {
            score += 40;
        }
    }
    score
}
