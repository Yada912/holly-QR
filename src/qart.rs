//! QArt-style data-bit steering (after Russ Cox, "QArt Codes", 2012).
//!
//! Everything after the terminator is padding that decoders never read. Every ECC bit is a
//! GF(2)-linear function of the data bits, so every module in a block is an affine function
//! of that block's free padding bits. We pick the free bits by incremental Gauss-Jordan
//! elimination, taking modules in order of visual importance, so that as many important
//! modules as possible already have the colour the picture wants — *with zero decoding cost*.

use crate::qr::*;

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct QartStats {
    pub free_bits: usize,
    pub constrained_modules: usize,
    pub data_modules: usize,
    pub agree_weighted: f64,
    pub agree_fraction: f64,
}

#[derive(Clone)]
struct BitSet(Vec<u64>);
impl BitSet {
    fn new(n: usize) -> Self {
        BitSet(vec![0; n.div_ceil(64)])
    }
    fn get(&self, i: usize) -> bool {
        self.0[i >> 6] >> (i & 63) & 1 == 1
    }
    fn set(&mut self, i: usize) {
        self.0[i >> 6] |= 1 << (i & 63);
    }
    fn xor(&mut self, o: &BitSet) {
        for (a, b) in self.0.iter_mut().zip(&o.0) {
            *a ^= b;
        }
    }
    fn first(&self) -> Option<usize> {
        self.0.iter().enumerate().find(|(_, w)| **w != 0).map(|(i, w)| i * 64 + w.trailing_zeros() as usize)
    }
}

struct BlockSys {
    /// var index -> (cw, bit)
    vars: Vec<(usize, u8)>,
    /// for each ECC bit position (cw_in_ecc*8 + (7-bit)) the dependence on vars
    ecc_rows: Vec<BitSet>,
    ecc_const: Vec<u8>,
    data_len: usize,
    free_from: usize,
    rows: Vec<(usize, BitSet, bool)>,
}

impl BlockSys {
    fn new(base: &[u8], free_from: usize, div: &[u8]) -> Self {
        let dl = base.len();
        let mut fixed = base.to_vec();
        for b in fixed.iter_mut().skip(free_from) {
            *b = 0;
        }
        let ecc_const = rs_remainder(&fixed, div);
        let mut vars = vec![];
        for cw in free_from..dl {
            for bit in (0..8).rev() {
                vars.push((cw, bit as u8));
            }
        }
        let el = div.len();
        let mut ecc_rows = vec![BitSet::new(vars.len()); el * 8];
        for (vi, &(cw, bit)) in vars.iter().enumerate() {
            let mut e = vec![0u8; dl];
            e[cw] = 1 << bit;
            let r = rs_remainder(&e, div);
            for (j, &byte) in r.iter().enumerate() {
                for k in 0..8 {
                    if byte >> (7 - k) & 1 == 1 {
                        ecc_rows[j * 8 + k].set(vi);
                    }
                }
            }
        }
        BlockSys { vars, ecc_rows, ecc_const, data_len: dl, free_from, rows: vec![] }
    }

    /// row & constant for a codeword bit
    fn row_of(&self, cw: usize, bit: u8, base: &[u8]) -> (BitSet, bool) {
        let n = self.vars.len();
        if cw < self.data_len {
            let mut r = BitSet::new(n);
            if cw >= self.free_from {
                let vi = (cw - self.free_from) * 8 + (7 - bit as usize);
                r.set(vi);
                (r, false)
            } else {
                (r, base[cw] >> bit & 1 == 1)
            }
        } else {
            let j = cw - self.data_len;
            let idx = j * 8 + (7 - bit as usize);
            (self.ecc_rows[idx].clone(), self.ecc_const[j] >> bit & 1 == 1)
        }
    }

    /// Try to add constraint row·x = rhs. Returns true if newly constrained.
    fn add(&mut self, mut row: BitSet, mut rhs: bool) -> bool {
        for (p, r, b) in &self.rows {
            if row.get(*p) {
                row.xor(r);
                rhs ^= *b;
            }
        }
        let Some(p) = row.first() else { return false };
        for (_, r, b) in self.rows.iter_mut() {
            if r.get(p) {
                r.xor(&row);
                *b ^= rhs;
            }
        }
        self.rows.push((p, row, rhs));
        true
    }

    fn solution(&self) -> Vec<bool> {
        let mut x = vec![false; self.vars.len()];
        for (p, _, b) in &self.rows {
            x[*p] = *b; // non-pivot vars are 0 and every row contains only its own pivot among pivots
        }
        x
    }
}

/// Choose free padding bits so the symbol matches `want` (Some(true)=dark) as well as possible,
/// taking modules in descending `weight`. Returns the symbol and stats.
pub fn steer(plan: &DataPlan, layout: &Layout, mask: u8, want: &[Option<bool>], weight: &[f32]) -> (Symbol, QartStats) {
    let size = layout.size;
    let div = rs_divisor(layout.blocks[0].ecc_len);
    let mut systems: Vec<BlockSys> = layout
        .blocks
        .iter()
        .map(|b| {
            let base = &plan.data[b.data_offset..b.data_offset + b.data_len];
            let free_from = plan.fixed.saturating_sub(b.data_offset).min(b.data_len);
            BlockSys::new(base, free_from, &div)
        })
        .collect();
    let mut order: Vec<usize> = (0..size * size).filter(|&k| layout.roles[k] == Role::Data && want[k].is_some()).collect();
    order.sort_by(|&a, &b| weight[b].partial_cmp(&weight[a]).unwrap_or(std::cmp::Ordering::Equal));
    let mut stats = QartStats { free_bits: systems.iter().map(|s| s.vars.len()).sum(), ..Default::default() };
    for &k in &order {
        let r = layout.bitref[k].unwrap();
        let (x, y) = (k % size, k / size);
        let sys = &mut systems[r.block as usize];
        if sys.vars.is_empty() || sys.rows.len() == sys.vars.len() {
            continue;
        }
        let b = &layout.blocks[r.block as usize];
        let base = &plan.data[b.data_offset..b.data_offset + b.data_len];
        let (row, c) = sys.row_of(r.cw as usize, r.bit, base);
        let target = want[k].unwrap() ^ mask_bit(mask, x, y);
        if sys.add(row, target ^ c) {
            stats.constrained_modules += 1;
        }
    }
    let mut data = plan.data.clone();
    for (bi, sys) in systems.iter().enumerate() {
        let off = layout.blocks[bi].data_offset;
        for (vi, v) in sys.solution().into_iter().enumerate() {
            let (cw, bit) = sys.vars[vi];
            let byte = &mut data[off + cw];
            if v {
                *byte |= 1 << bit;
            } else {
                *byte &= !(1 << bit);
            }
        }
    }
    let sym = build_symbol(layout, make_codewords(layout, &data), mask, plan.fixed);
    let (mut wa, mut wt, mut na, mut nt) = (0.0, 0.0, 0usize, 0usize);
    for k in 0..size * size {
        if layout.roles[k] != Role::Data {
            continue;
        }
        if let Some(w) = want[k] {
            nt += 1;
            wt += weight[k] as f64;
            if sym.modules[k] == w {
                na += 1;
                wa += weight[k] as f64;
            }
        }
    }
    stats.data_modules = nt;
    stats.agree_fraction = na as f64 / nt.max(1) as f64;
    stats.agree_weighted = wa / wt.max(1e-9);
    (sym, stats)
}

/// Weighted agreement of the fixed (function) modules for a mask — used to choose the mask.
pub fn function_agreement(layout: &Layout, mask: u8, want: &[Option<bool>], weight: &[f32]) -> f64 {
    let f = function_values(layout, mask);
    let mut s = 0.0;
    for k in 0..f.len() {
        if layout.roles[k].is_function() {
            if let Some(w) = want[k] {
                s += if f[k] == w { weight[k] as f64 } else { -(weight[k] as f64) };
            }
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn steering_keeps_message_and_matches_target() {
        let plan = plan_data("https://example.com", ModeChoice::Byte, Ecc::M, 8, 8).unwrap();
        let layout = Layout::new(plan.version, plan.ecc);
        let n = layout.size;
        // target: left half dark, right half light
        let want: Vec<Option<bool>> = (0..n * n).map(|k| Some((k % n) < n / 2)).collect();
        let weight = vec![1.0f32; n * n];
        let (sym, st) = steer(&plan, &layout, 2, &want, &weight);
        // every constrained module must match; the rest are a coin flip
        let floor = st.constrained_modules as f64 / st.data_modules as f64;
        assert!(st.agree_fraction >= floor + 0.15, "{st:?}");
        // message codewords untouched
        let cw = &sym.codewords[0];
        assert_eq!(&cw[..plan.fixed.min(cw.len())], &plan.data[..plan.fixed.min(cw.len())]);
    }
}
