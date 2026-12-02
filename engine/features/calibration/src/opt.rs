//! Samplers for multistart and ultra starting points: a seeded RNG, Latin hypercube and scrambled Sobol. They are
//! not optimizers; every optimizer runs on the engine's fitting core (src/nitro.rs).
// ------------------------------------------------------------------ random numbers

/// xoshiro256** seeded by splitmix64; uniform in [0, 1), Box-Muller normals.
pub struct Rng([u64; 4]);
impl Rng {
    pub fn new(seed: u64) -> Rng {
        let mut z = seed;
        let mut next = || { z = z.wrapping_add(0x9E3779B97F4A7C15); let mut x = z; x = (x ^ (x >> 30)).wrapping_mul(0xBF58476D1CE4E5B9); x = (x ^ (x >> 27)).wrapping_mul(0x94D049BB133111EB); x ^ (x >> 31) };
        Rng([next(), next(), next(), next()])
    }
    pub fn u64(&mut self) -> u64 {
        let s = &mut self.0;
        let r = s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = s[1] << 17;
        s[2] ^= s[0]; s[3] ^= s[1]; s[1] ^= s[2]; s[0] ^= s[3]; s[2] ^= t; s[3] = s[3].rotate_left(45);
        r
    }
    pub fn uniform(&mut self) -> f64 { (self.u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64) }
    pub fn normal(&mut self) -> f64 {
        let u = 1.0 - self.uniform();
        (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * self.uniform()).cos()
    }
    pub fn below(&mut self, n: usize) -> usize { (self.uniform() * n as f64) as usize % n.max(1) }
    pub fn shuffle<T>(&mut self, v: &mut [T]) { for i in (1..v.len()).rev() { v.swap(i, self.below(i + 1)); } }
}

// ------------------------------------------------------------------ samplers (unit cube)

/// Latin hypercube as scipy's LatinHypercube(scramble=True): (permutation - U) / n.
pub fn lhs(n: usize, d: usize, rng: &mut Rng) -> Vec<Vec<f64>> {
    let mut u: Vec<Vec<f64>> = (0..n).map(|_| (0..d).map(|_| rng.uniform()).collect()).collect();
    for j in 0..d {
        let mut p: Vec<usize> = (1..=n).collect();
        rng.shuffle(&mut p);
        for i in 0..n { u[i][j] = (p[i] as f64 - u[i][j]) / n as f64; }
    }
    u
}

pub const SOBOL_MAX_DIM: usize = 1000;

/// Scrambled Sobol (Joe-Kuo direction numbers, linear matrix scramble + digital shift, Gray-code
/// order), the construction of scipy's Sobol(scramble=True); the random scramble is our own.
pub fn sobol(n: usize, d: usize, rng: &mut Rng) -> Vec<Vec<f64>> {
    const BITS: usize = 30;
    assert!(d <= SOBOL_MAX_DIM);
    let table: Vec<Vec<u64>> = include_str!("sobol.txt").lines().filter(|l| !l.starts_with('#'))
        .take(d).map(|l| l.split_whitespace().map(|x| x.parse().unwrap()).collect()).collect();
    let mut dirs = vec![[0u64; BITS]; d];
    for (j, row) in table.iter().enumerate() {
        let (p, m) = (row[0], 63 - row[0].leading_zeros() as usize);
        let v = &mut dirs[j];
        if m == 0 { v.iter_mut().for_each(|x| *x = 1); }
        for k in 0..m.min(BITS) { v[k] = row[1 + k]; }
        for k in m.max(if m == 0 { BITS } else { 0 })..BITS {
            let mut nv = v[k - m];
            let mut pow2 = 1u64;
            for q in 0..m {
                pow2 <<= 1;
                if (p >> (m - 1 - q)) & 1 == 1 { nv ^= pow2 * v[k - q - 1]; }
            }
            v[k] = nv;
        }
        for k in 0..BITS { v[k] <<= BITS - 1 - k; }
        // linear matrix scramble: bit r of each direction number <- XOR of L[r][c] * bit c (c <= r, L[r][r] = 1)
        let l: Vec<u64> = (0..BITS).map(|r| (rng.u64() & ((1u64 << r) - 1)) | (1 << r)).collect();
        for x in v.iter_mut() {
            let bit = |c: usize| (*x >> (BITS - 1 - c)) & 1;
            let mut y = 0;
            for (r, lr) in l.iter().enumerate() {
                let b = (0..=r).filter(|&c| (lr >> c) & 1 == 1).fold(0, |a, c| a ^ bit(c));
                y |= b << (BITS - 1 - r);
            }
            *x = y;
        }
    }
    let mut q: Vec<u64> = (0..d).map(|_| rng.u64() & ((1 << BITS) - 1)).collect(); // digital shift
    let scale = 1.0 / (1u64 << BITS) as f64;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        if i > 0 {
            let c = (i as u64).trailing_zeros() as usize;
            for j in 0..d { q[j] ^= dirs[j][c.min(BITS - 1)]; }
        }
        out.push(q.iter().map(|&x| x as f64 * scale).collect());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samplers_fill_the_cube() {
        let mut r = Rng::new(3);
        for pts in [lhs(16, 3, &mut r), sobol(16, 3, &mut r)] {
            assert!(pts.iter().flatten().all(|v| (0.0..1.0).contains(v)));
            for j in 0..3 { // one point per 1/16 stratum in each coordinate (both are (0,m,s)-stratified in 1D)
                let mut cells: Vec<usize> = pts.iter().map(|p| (p[j] * 16.0) as usize).collect();
                cells.sort();
                assert_eq!(cells, (0..16).collect::<Vec<_>>());
            }
        }
    }
}
