//! Clean-room QR Code Model 2 encoder (ISO/IEC 18004) built for *control*, not just output.
//!
//! Unlike a normal encoder it exposes everything an "un-QR-ing" pipeline needs:
//! the role of every module, which codeword bit every data module carries, the
//! Reed-Solomon block structure, and which data bits are *free* (padding after the
//! terminator, ignored by every decoder) so that they can be chosen to match a picture.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Ecc {
    L,
    #[default]
    M,
    Q,
    H,
}

impl Ecc {
    fn idx(self) -> usize {
        match self {
            Ecc::L => 0,
            Ecc::M => 1,
            Ecc::Q => 2,
            Ecc::H => 3,
        }
    }
    fn format_bits(self) -> u32 {
        match self {
            Ecc::L => 1,
            Ecc::M => 0,
            Ecc::Q => 3,
            Ecc::H => 2,
        }
    }
    pub fn all() -> [Ecc; 4] {
        [Ecc::L, Ecc::M, Ecc::Q, Ecc::H]
    }
}

#[rustfmt::skip]
const ECC_PER_BLOCK: [[i8; 41]; 4] = [
    [-1, 7,10,15,20,26,18,20,24,30,18,20,24,26,30,22,24,28,30,28,28,28,28,30,30,26,28,30,30,30,30,30,30,30,30,30,30,30,30,30,30],
    [-1,10,16,26,18,24,16,18,22,22,26,30,22,22,24,24,28,28,26,26,26,26,28,28,28,28,28,28,28,28,28,28,28,28,28,28,28,28,28,28,28],
    [-1,13,22,18,26,18,24,18,22,20,24,28,26,24,20,30,24,28,28,26,30,28,30,30,30,30,28,30,30,30,30,30,30,30,30,30,30,30,30,30,30],
    [-1,17,28,22,16,22,28,26,26,24,28,24,28,22,24,24,30,28,28,26,28,30,24,30,30,30,30,30,30,30,30,30,30,30,30,30,30,30,30,30,30],
];
#[rustfmt::skip]
const NUM_BLOCKS: [[i8; 41]; 4] = [
    [-1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8, 8, 9, 9,10,12,12,12,13,14,15,16,17,18,19,19,20,21,22,24,25],
    [-1, 1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9,10,10,11,13,14,16,17,17,18,20,21,23,25,26,28,29,31,33,35,37,38,40,43,45,47,49],
    [-1, 1, 1, 2, 2, 4, 4, 6, 6, 8, 8, 8,10,12,16,12,17,16,18,21,20,23,23,25,27,29,34,34,35,38,40,43,45,48,51,53,56,59,62,65,68],
    [-1, 1, 1, 2, 4, 4, 4, 5, 6, 8, 8,11,11,16,16,18,16,19,21,25,25,25,34,30,32,35,37,40,42,45,48,51,54,57,60,63,66,70,74,77,81],
];

/// Role of a module. Scanners use each role differently, so the renderer styles each separately.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Finder,
    Separator,
    Timing,
    Alignment,
    Format,
    Version,
    DarkModule,
    Data,
    Remainder,
}

impl Role {
    pub fn is_function(self) -> bool {
        !matches!(self, Role::Data | Role::Remainder)
    }
}

pub fn size_of(version: u8) -> usize {
    version as usize * 4 + 17
}

pub fn raw_data_modules(ver: u8) -> usize {
    let v = ver as usize;
    let mut r = (16 * v + 128) * v + 64;
    if v >= 2 {
        let na = v / 7 + 2;
        r -= (25 * na - 10) * na - 55;
        if v >= 7 {
            r -= 36;
        }
    }
    r
}

pub fn ecc_per_block(ver: u8, ecc: Ecc) -> usize {
    ECC_PER_BLOCK[ecc.idx()][ver as usize] as usize
}
pub fn num_blocks(ver: u8, ecc: Ecc) -> usize {
    NUM_BLOCKS[ecc.idx()][ver as usize] as usize
}
pub fn data_codewords(ver: u8, ecc: Ecc) -> usize {
    raw_data_modules(ver) / 8 - ecc_per_block(ver, ecc) * num_blocks(ver, ecc)
}

pub fn alignment_positions(ver: u8) -> Vec<usize> {
    if ver == 1 {
        return vec![];
    }
    let v = ver as i32;
    let na = v / 7 + 2;
    let step = (v * 8 + na * 3 + 5) / (na * 4 - 4) * 2;
    let size = size_of(ver) as i32;
    let mut r: Vec<usize> = (0..na - 1).map(|i| (size - 7 - i * step) as usize).collect();
    r.push(6);
    r.reverse();
    r
}

// ---------------------------------------------------------------- GF(256) / Reed-Solomon

pub fn gf_mul(x: u8, y: u8) -> u8 {
    let mut z: u32 = 0;
    for i in (0..8).rev() {
        z = (z << 1) ^ ((z >> 7) * 0x11D);
        z ^= ((y as u32 >> i) & 1) * x as u32;
    }
    z as u8
}

pub fn rs_divisor(degree: usize) -> Vec<u8> {
    let mut r = vec![0u8; degree];
    r[degree - 1] = 1;
    let mut root = 1u8;
    for _ in 0..degree {
        for j in 0..degree {
            r[j] = gf_mul(r[j], root);
            if j + 1 < degree {
                r[j] ^= r[j + 1];
            }
        }
        root = gf_mul(root, 2);
    }
    r
}

pub fn rs_remainder(data: &[u8], div: &[u8]) -> Vec<u8> {
    let mut r = vec![0u8; div.len()];
    for &b in data {
        let f = b ^ r.remove(0);
        r.push(0);
        for (x, &y) in r.iter_mut().zip(div) {
            *x ^= gf_mul(y, f);
        }
    }
    r
}

// ---------------------------------------------------------------- Segments

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ModeChoice {
    #[default]
    Auto,
    Numeric,
    Alphanumeric,
    Byte,
}

const ALNUM: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";

#[derive(Default, Clone)]
pub struct BitBuf(pub Vec<bool>);
impl BitBuf {
    pub fn push(&mut self, val: u32, n: usize) {
        for i in (0..n).rev() {
            self.0.push((val >> i) & 1 == 1);
        }
    }
}

fn count_bits(mode: ModeChoice, ver: u8) -> usize {
    let g = if ver <= 9 { 0 } else if ver <= 26 { 1 } else { 2 };
    match mode {
        ModeChoice::Numeric => [10, 12, 14][g],
        ModeChoice::Alphanumeric => [9, 11, 13][g],
        _ => [8, 16, 16][g],
    }
}

pub fn pick_mode(text: &str, m: ModeChoice) -> ModeChoice {
    match m {
        ModeChoice::Auto => {
            if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) {
                ModeChoice::Numeric
            } else if !text.is_empty() && text.chars().all(|c| ALNUM.contains(c)) {
                ModeChoice::Alphanumeric
            } else {
                ModeChoice::Byte
            }
        }
        x => x,
    }
}

/// Encode the payload (mode + count + data) for a given version. Returns None if mode can't hold text.
pub fn payload_bits(text: &str, mode: ModeChoice, ver: u8) -> Option<BitBuf> {
    let mode = pick_mode(text, mode);
    let mut b = BitBuf::default();
    match mode {
        ModeChoice::Numeric => {
            if !text.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            b.push(1, 4);
            b.push(text.len() as u32, count_bits(mode, ver));
            for chunk in text.as_bytes().chunks(3) {
                let v = chunk.iter().fold(0u32, |a, &c| a * 10 + (c - b'0') as u32);
                b.push(v, chunk.len() * 3 + 1);
            }
        }
        ModeChoice::Alphanumeric => {
            let idx: Option<Vec<u32>> = text.chars().map(|c| ALNUM.find(c).map(|i| i as u32)).collect();
            let idx = idx?;
            b.push(2, 4);
            b.push(idx.len() as u32, count_bits(mode, ver));
            for p in idx.chunks(2) {
                if p.len() == 2 {
                    b.push(p[0] * 45 + p[1], 11);
                } else {
                    b.push(p[0], 6);
                }
            }
        }
        _ => {
            let bytes = text.as_bytes();
            b.push(4, 4);
            b.push(bytes.len() as u32, count_bits(ModeChoice::Byte, ver));
            for &c in bytes {
                b.push(c as u32, 8);
            }
        }
    }
    if b.0.len() > 4 + count_bits(mode, ver) && {
        // count overflow check
        let max = 1usize << count_bits(mode, ver);
        let n = if mode == ModeChoice::Byte { text.len() } else { text.chars().count() };
        n >= max
    } {
        return None;
    }
    Some(b)
}

// ---------------------------------------------------------------- Layout

/// Where a module's bit comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BitRef {
    pub block: u16,
    /// index of the codeword inside its block (data codewords first, then ECC)
    pub cw: u16,
    /// bit inside the codeword, 7 = MSB
    pub bit: u8,
}

#[derive(Clone, Debug)]
pub struct BlockInfo {
    pub data_len: usize,
    pub ecc_len: usize,
    /// offset of this block's first data codeword in the (non-interleaved) data codeword sequence
    pub data_offset: usize,
}

/// Geometry of a (version, ecc) symbol independent of content.
#[derive(Clone, Debug)]
pub struct Layout {
    pub version: u8,
    pub ecc: Ecc,
    pub size: usize,
    pub roles: Vec<Role>,
    pub bitref: Vec<Option<BitRef>>,
    pub blocks: Vec<BlockInfo>,
}

impl Layout {
    pub fn new(version: u8, ecc: Ecc) -> Layout {
        let size = size_of(version);
        let mut roles = vec![Role::Data; size * size];
        let set = |x: usize, y: usize, r: Role, roles: &mut Vec<Role>| roles[y * size + x] = r;
        // timing
        for i in 0..size {
            set(6, i, Role::Timing, &mut roles);
            set(i, 6, Role::Timing, &mut roles);
        }
        // finders + separators
        for &(cx, cy) in &[(3i32, 3i32), (size as i32 - 4, 3), (3, size as i32 - 4)] {
            for dy in -4..=4i32 {
                for dx in -4..=4i32 {
                    let (x, y) = (cx + dx, cy + dy);
                    if x < 0 || y < 0 || x >= size as i32 || y >= size as i32 {
                        continue;
                    }
                    let d = dx.abs().max(dy.abs());
                    let r = if d == 4 { Role::Separator } else { Role::Finder };
                    set(x as usize, y as usize, r, &mut roles);
                }
            }
        }
        // alignment
        let ap = alignment_positions(version);
        let n = ap.len();
        for i in 0..n {
            for j in 0..n {
                if (i == 0 && j == 0) || (i == 0 && j == n - 1) || (i == n - 1 && j == 0) {
                    continue;
                }
                for dy in -2..=2i32 {
                    for dx in -2..=2i32 {
                        set((ap[i] as i32 + dx) as usize, (ap[j] as i32 + dy) as usize, Role::Alignment, &mut roles);
                    }
                }
            }
        }
        // format
        for i in 0..9 {
            if roles[8 * size + i] != Role::Timing {
                set(i, 8, Role::Format, &mut roles);
            }
            if roles[i * size + 8] != Role::Timing {
                set(8, i, Role::Format, &mut roles);
            }
        }
        for i in 0..8 {
            set(size - 1 - i, 8, Role::Format, &mut roles);
            set(8, size - 1 - i, Role::Format, &mut roles);
        }
        set(8, size - 8, Role::DarkModule, &mut roles);
        if version >= 7 {
            for i in 0..18 {
                let a = size - 11 + i % 3;
                let b = i / 3;
                set(a, b, Role::Version, &mut roles);
                set(b, a, Role::Version, &mut roles);
            }
        }
        // blocks
        let nb = num_blocks(version, ecc);
        let el = ecc_per_block(version, ecc);
        let raw_cw = raw_data_modules(version) / 8;
        let n_short = nb - raw_cw % nb;
        let short_len = raw_cw / nb;
        let mut blocks = Vec::with_capacity(nb);
        let mut off = 0;
        for i in 0..nb {
            let dl = short_len - el + if i < n_short { 0 } else { 1 };
            blocks.push(BlockInfo { data_len: dl, ecc_len: el, data_offset: off });
            off += dl;
        }
        // interleave order: list of (block, cw) in stream order
        let mut stream: Vec<(u16, u16)> = Vec::with_capacity(raw_cw);
        let max_dl = blocks.iter().map(|b| b.data_len).max().unwrap();
        for i in 0..max_dl {
            for (j, b) in blocks.iter().enumerate() {
                if i < b.data_len {
                    stream.push((j as u16, i as u16));
                }
            }
        }
        for i in 0..el {
            for (j, b) in blocks.iter().enumerate() {
                stream.push((j as u16, (b.data_len + i) as u16));
            }
        }
        // zigzag placement
        let mut bitref = vec![None; size * size];
        let total_bits = stream.len() * 8;
        let mut i = 0usize;
        let mut right = size as i32 - 1;
        while right >= 1 {
            if right == 6 {
                right = 5;
            }
            for vert in 0..size {
                for j in 0..2 {
                    let x = (right - j) as usize;
                    let upward = ((right + 1) & 2) == 0;
                    let y = if upward { size - 1 - vert } else { vert };
                    let k = y * size + x;
                    if roles[k] == Role::Data {
                        if i < total_bits {
                            let (b, cw) = stream[i >> 3];
                            bitref[k] = Some(BitRef { block: b, cw, bit: 7 - (i & 7) as u8 });
                            i += 1;
                        } else {
                            roles[k] = Role::Remainder;
                        }
                    }
                }
            }
            right -= 2;
        }
        Layout { version, ecc, size, roles, bitref, blocks }
    }

    pub fn data_capacity_bits(&self) -> usize {
        data_codewords(self.version, self.ecc) * 8
    }
}

// ---------------------------------------------------------------- masks / format / version

pub fn mask_bit(mask: u8, x: usize, y: usize) -> bool {
    match mask {
        0 => (x + y) % 2 == 0,
        1 => y % 2 == 0,
        2 => x % 3 == 0,
        3 => (x + y) % 3 == 0,
        4 => (x / 3 + y / 2) % 2 == 0,
        5 => x * y % 2 + x * y % 3 == 0,
        6 => (x * y % 2 + x * y % 3) % 2 == 0,
        7 => ((x + y) % 2 + x * y % 3) % 2 == 0,
        _ => unreachable!(),
    }
}

pub fn format_word(ecc: Ecc, mask: u8) -> u32 {
    let data = ecc.format_bits() << 3 | mask as u32;
    let mut rem = data;
    for _ in 0..10 {
        rem = (rem << 1) ^ ((rem >> 9) * 0x537);
    }
    (data << 10 | rem) ^ 0x5412
}

pub fn version_word(ver: u8) -> u32 {
    let mut rem = ver as u32;
    for _ in 0..12 {
        rem = (rem << 1) ^ ((rem >> 11) * 0x1F25);
    }
    (ver as u32) << 12 | rem
}

/// Values of all function modules (format/version included) for a mask.
pub fn function_values(layout: &Layout, mask: u8) -> Vec<bool> {
    let size = layout.size;
    let mut m = vec![false; size * size];
    let mut set = |x: usize, y: usize, v: bool| m[y * size + x] = v;
    for i in 0..size {
        set(6, i, i % 2 == 0);
        set(i, 6, i % 2 == 0);
    }
    for &(cx, cy) in &[(3i32, 3i32), (size as i32 - 4, 3), (3, size as i32 - 4)] {
        for dy in -4..=4i32 {
            for dx in -4..=4i32 {
                let (x, y) = (cx + dx, cy + dy);
                if x < 0 || y < 0 || x >= size as i32 || y >= size as i32 {
                    continue;
                }
                let d = dx.abs().max(dy.abs());
                set(x as usize, y as usize, d != 2 && d != 4);
            }
        }
    }
    let ap = alignment_positions(layout.version);
    let n = ap.len();
    for i in 0..n {
        for j in 0..n {
            if (i == 0 && j == 0) || (i == 0 && j == n - 1) || (i == n - 1 && j == 0) {
                continue;
            }
            for dy in -2..=2i32 {
                for dx in -2..=2i32 {
                    set((ap[i] as i32 + dx) as usize, (ap[j] as i32 + dy) as usize, dx.abs().max(dy.abs()) != 1);
                }
            }
        }
    }
    let bits = format_word(layout.ecc, mask);
    let g = |i: u32| (bits >> i) & 1 == 1;
    for i in 0..6 {
        set(8, i, g(i as u32));
    }
    set(8, 7, g(6));
    set(8, 8, g(7));
    set(7, 8, g(8));
    for i in 9..15 {
        set(14 - i, 8, g(i as u32));
    }
    for i in 0..8 {
        set(size - 1 - i, 8, g(i as u32));
    }
    for i in 8..15 {
        set(8, size - 15 + i, g(i as u32));
    }
    set(8, size - 8, true);
    if layout.version >= 7 {
        let vb = version_word(layout.version);
        for i in 0..18 {
            let bit = (vb >> i) & 1 == 1;
            let a = size - 11 + i % 3;
            let b = i / 3;
            set(a, b, bit);
            set(b, a, bit);
        }
    }
    m
}

// ---------------------------------------------------------------- Symbol

/// A fully specified symbol: layout + codewords + mask.
#[derive(Clone, Debug)]
pub struct Symbol {
    pub layout: Layout,
    pub mask: u8,
    /// per-block codewords (data then ECC)
    pub codewords: Vec<Vec<u8>>,
    /// final module values, true = dark
    pub modules: Vec<bool>,
    /// number of leading data codewords that carry the message (+terminator); the rest is free padding
    pub fixed_data_codewords: usize,
}

impl Symbol {
    pub fn size(&self) -> usize {
        self.layout.size
    }
    pub fn get(&self, x: usize, y: usize) -> bool {
        self.modules[y * self.layout.size + x]
    }
    pub fn role(&self, x: usize, y: usize) -> Role {
        self.layout.roles[y * self.layout.size + x]
    }
}

/// The message part of the data codewords and the free region after it.
#[derive(Clone, Debug)]
pub struct DataPlan {
    pub version: u8,
    pub ecc: Ecc,
    /// all data codewords with standard padding (0xEC/0x11)
    pub data: Vec<u8>,
    /// codewords [0, fixed) are message+terminator; [fixed, len) are free
    pub fixed: usize,
}

pub fn plan_data(text: &str, mode: ModeChoice, ecc: Ecc, min_version: u8, max_version: u8) -> Option<DataPlan> {
    for ver in min_version.max(1)..=max_version.min(40) {
        let cap = data_codewords(ver, ecc) * 8;
        let Some(mut b) = payload_bits(text, mode, ver) else { continue };
        if b.0.len() > cap {
            continue;
        }
        let term = (cap - b.0.len()).min(4);
        b.push(0, term);
        while b.0.len() % 8 != 0 {
            b.0.push(false);
        }
        let fixed = b.0.len() / 8;
        let mut pad = 0xECu32;
        while b.0.len() < cap {
            b.push(pad, 8);
            pad ^= 0xEC ^ 0x11;
        }
        let data: Vec<u8> = b.0.chunks(8).map(|c| c.iter().fold(0u8, |a, &v| a << 1 | v as u8)).collect();
        // free bits only valid if the terminator fully fits (4 bits) so decoders stop
        let fixed = if term == 4 { fixed } else { data.len() };
        return Some(DataPlan { version: ver, ecc, data, fixed });
    }
    None
}

/// Split data into blocks and append ECC.
pub fn make_codewords(layout: &Layout, data: &[u8]) -> Vec<Vec<u8>> {
    let div = rs_divisor(layout.blocks[0].ecc_len);
    layout
        .blocks
        .iter()
        .map(|b| {
            let d = &data[b.data_offset..b.data_offset + b.data_len];
            let mut v = d.to_vec();
            v.extend(rs_remainder(d, &div));
            v
        })
        .collect()
}

pub fn build_symbol(layout: &Layout, codewords: Vec<Vec<u8>>, mask: u8, fixed: usize) -> Symbol {
    let size = layout.size;
    let mut modules = function_values(layout, mask);
    for y in 0..size {
        for x in 0..size {
            let k = y * size + x;
            match layout.roles[k] {
                Role::Data => {
                    let r = layout.bitref[k].unwrap();
                    let v = (codewords[r.block as usize][r.cw as usize] >> r.bit) & 1 == 1;
                    modules[k] = v ^ mask_bit(mask, x, y);
                }
                Role::Remainder => modules[k] = mask_bit(mask, x, y),
                _ => {}
            }
        }
    }
    Symbol { layout: layout.clone(), mask, codewords, modules, fixed_data_codewords: fixed }
}

/// ISO penalty score (lower = better) used for automatic mask choice on plain codes.
pub fn penalty(sym: &Symbol) -> i64 {
    let n = sym.size();
    let g = |x: usize, y: usize| sym.modules[y * n + x];
    let mut p = 0i64;
    // N1 runs + N3 finder-like
    for pass in 0..2 {
        for a in 0..n {
            let mut run = 0;
            let mut col = false;
            let line: Vec<bool> = (0..n).map(|b| if pass == 0 { g(b, a) } else { g(a, b) }).collect();
            for (b, &v) in line.iter().enumerate() {
                if b == 0 || v != col {
                    if run >= 5 {
                        p += 3 + (run - 5);
                    }
                    run = 1;
                    col = v;
                } else {
                    run += 1;
                }
            }
            if run >= 5 {
                p += 3 + (run - 5);
            }
            let pat = [true, false, true, true, true, false, true];
            for b in 0..n.saturating_sub(6) {
                if (0..7).all(|i| line[b + i] == pat[i]) {
                    let before = (b >= 4) && (b - 4..b).all(|i| !line[i]);
                    let after = (b + 11 <= n) && (b + 7..b + 11).all(|i| !line[i]);
                    if before || after {
                        p += 40;
                    }
                }
            }
        }
    }
    for y in 0..n - 1 {
        for x in 0..n - 1 {
            let c = g(x, y);
            if c == g(x + 1, y) && c == g(x, y + 1) && c == g(x + 1, y + 1) {
                p += 3;
            }
        }
    }
    let dark = sym.modules.iter().filter(|&&v| v).count() as i64;
    let total = (n * n) as i64;
    let k = ((dark * 20 - total * 10).abs() + total - 1) / total - 1;
    p + k.max(0) * 10
}

/// Plain encode: text -> symbol (standard padding, mask by penalty unless given).
pub fn encode(text: &str, mode: ModeChoice, ecc: Ecc, min_version: u8, mask: Option<u8>) -> Option<Symbol> {
    let plan = plan_data(text, mode, ecc, min_version, 40)?;
    let layout = Layout::new(plan.version, ecc);
    let cw = make_codewords(&layout, &plan.data);
    match mask {
        Some(m) => Some(build_symbol(&layout, cw, m, plan.fixed)),
        None => (0..8)
            .map(|m| build_symbol(&layout, cw.clone(), m, plan.fixed))
            .min_by_key(penalty),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qrcodegen::{QrCode, QrCodeEcc, QrSegment, Version, Mask};

    fn ref_code(text: &str, ecc: Ecc, ver: u8, mask: u8) -> QrCode {
        let e = match ecc {
            Ecc::L => QrCodeEcc::Low,
            Ecc::M => QrCodeEcc::Medium,
            Ecc::Q => QrCodeEcc::Quartile,
            Ecc::H => QrCodeEcc::High,
        };
        let segs = vec![QrSegment::make_bytes(text.as_bytes())];
        QrCode::encode_segments_advanced(&segs, e, Version::new(ver), Version::new(ver), Some(Mask::new(mask)), false).unwrap()
    }

    #[test]
    fn matches_reference_encoder_all_versions() {
        for ver in 1..=40u8 {
            for ecc in Ecc::all() {
                let mask = (ver % 8) as u8;
                let text = "HQR";
                let plan = plan_data(text, ModeChoice::Byte, ecc, ver, ver).unwrap();
                let layout = Layout::new(ver, ecc);
                let sym = build_symbol(&layout, make_codewords(&layout, &plan.data), mask, plan.fixed);
                let r = ref_code(text, ecc, ver, mask);
                for y in 0..sym.size() {
                    for x in 0..sym.size() {
                        assert_eq!(sym.get(x, y), r.get_module(x as i32, y as i32), "v{ver} {ecc:?} ({x},{y})");
                    }
                }
            }
        }
    }
}
