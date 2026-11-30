//! Hwacha's own optimizers, for the methods the engine's fitting core (roadrunner_nitro::fit, rev 909d069) has
//! no equivalent of: Levenberg-Marquardt, Nelder-Mead, dual annealing (and the L-BFGS-B its local searches use).
//! trf, L-BFGS-B as a method, DE, PSO and SHADE run on the engine (src/nitro.rs). Written after the scipy 1.18
//! algorithms the Python engine called (same defaults, tolerances, step rules and messages where the algorithm
//! allows). Objectives take a batch of points so finite-difference columns and simplex shrinks run in parallel.
//! `Err(Stop)` = cancelled; it propagates out of every method.
use nalgebra::DMatrix;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stop;
pub type R<T> = Result<T, Stop>;
/// residual vectors for a batch of points
pub type ResFn<'a> = dyn Fn(&[Vec<f64>]) -> R<Vec<Vec<f64>>> + Sync + 'a;
/// costs for a batch of points
pub type CostFn<'a> = dyn Fn(&[Vec<f64>]) -> R<Vec<f64>> + Sync + 'a;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Status { Converged, MaxIter, Failed }

#[derive(Debug, Clone)]
pub struct Out { pub x: Vec<f64>, pub status: Status, pub message: String }

const EPS: f64 = f64::EPSILON;

fn dot(a: &[f64], b: &[f64]) -> f64 { a.iter().zip(b).map(|(x, y)| x * y).sum() }
fn norm(a: &[f64]) -> f64 { dot(a, a).sqrt() }
fn clip(x: &mut [f64], lo: &[f64], hi: &[f64]) { for i in 0..x.len() { x[i] = x[i].clamp(lo[i], hi[i]); } }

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

// ------------------------------------------------------------------ finite differences

/// scipy approx_derivative '2-point' steps: relative sqrt(eps) (or absolute `abs_step`), turned
/// one-sided so x + h stays in the bounds. Returns the exact dx per variable.
fn fd_steps(x: &[f64], lo: Option<(&[f64], &[f64])>, abs_step: Option<f64>) -> Vec<f64> {
    x.iter().enumerate().map(|(j, &xj)| {
        let sign = if xj >= 0.0 { 1.0 } else { -1.0 };
        let mut h = match abs_step {
            Some(a) => if (xj + a) - xj == 0.0 { EPS.sqrt() * sign * xj.abs().max(1.0) } else { a },
            None => EPS.sqrt() * sign * xj.abs().max(1.0),
        };
        if let Some((lb, ub)) = lo {
            let (ld, ud) = (xj - lb[j], ub[j] - xj);
            let xn = xj + h;
            let fitting = h.abs() <= ld.max(ud);
            if (xn < lb[j] || xn > ub[j]) && fitting { h = -h; }
            if !fitting { h = if ud >= ld { ud } else { -ld }; }
        }
        (xj + h) - xj
    }).collect()
}

fn shifted(x: &[f64], dx: &[f64]) -> Vec<Vec<f64>> {
    (0..x.len()).map(|j| { let mut p = x.to_vec(); p[j] += dx[j]; p }).collect()
}

/// Forward-difference Jacobian (m x n, row-major as DMatrix) of residuals at x, f0 = f(x).
fn jacobian(f: &ResFn, x: &[f64], f0: &[f64], bounds: Option<(&[f64], &[f64])>) -> R<DMatrix<f64>> {
    let dx = fd_steps(x, bounds, None);
    let fs = f(&shifted(x, &dx))?;
    Ok(DMatrix::from_fn(f0.len(), x.len(), |i, j| (fs[j][i] - f0[i]) / dx[j]))
}

/// Cost and gradient (forward differences, absolute step 1e-8 as scipy minimize) in one batch.
fn cost_grad(f: &CostFn, x: &[f64], lb: &[f64], ub: &[f64]) -> R<(f64, Vec<f64>)> {
    let dx = fd_steps(x, Some((lb, ub)), Some(1e-8));
    let mut pts = vec![x.to_vec()];
    pts.extend(shifted(x, &dx));
    let c = f(&pts)?;
    Ok((c[0], (0..x.len()).map(|j| (c[j + 1] - c[0]) / dx[j]).collect()))
}

// ------------------------------------------------------------------ trust-region least squares

/// Thin SVD (U m x n, s, V n x n) of a tall matrix.
fn svd(a: DMatrix<f64>) -> (DMatrix<f64>, Vec<f64>, DMatrix<f64>) {
    let s = a.svd(true, true);
    (s.u.unwrap(), s.singular_values.iter().copied().collect(), s.v_t.unwrap().transpose())
}

/// scipy solve_lsq_trust_region: min ||J p + f|| with ||p|| <= Delta via SVD (More's iteration on
/// the Levenberg-Marquardt parameter alpha). Returns (p, alpha).
fn solve_tr(n: usize, m: usize, uf: &[f64], s: &[f64], v: &DMatrix<f64>, delta: f64, initial_alpha: Option<f64>) -> (Vec<f64>, f64) {
    let vdot = |w: &[f64]| -> Vec<f64> { (0..n).map(|i| -(0..w.len()).map(|k| v[(i, k)] * w[k]).sum::<f64>()).collect() };
    let suf: Vec<f64> = s.iter().zip(uf).map(|(a, b)| a * b).collect();
    let (smax, smin) = (s.iter().cloned().fold(0.0, f64::max), s.iter().cloned().fold(f64::INFINITY, f64::min));
    let full_rank = m >= n && smin > EPS * m as f64 * smax;
    if full_rank {
        let p = vdot(&uf.iter().zip(s).map(|(a, b)| a / b).collect::<Vec<_>>());
        if norm(&p) <= delta { return (p, 0.0); }
    }
    let phi = |alpha: f64| {
        let w: Vec<f64> = suf.iter().zip(s).map(|(a, b)| a / (b * b + alpha)).collect();
        let pn = norm(&w);
        let d: f64 = suf.iter().zip(s).map(|(a, b)| a * a / (b * b + alpha).powi(3)).sum();
        (pn - delta, -d / pn)
    };
    let mut au = norm(&suf) / delta;
    let mut al = if full_rank { let (p, dp) = phi(0.0); -p / dp } else { 0.0 };
    let mut alpha = match initial_alpha { Some(a) if !(a == 0.0 && !full_rank) => a, _ => (0.001 * au).max((al * au).sqrt()) };
    for _ in 0..10 {
        if alpha < al || alpha > au { alpha = (0.001 * au).max((al * au).sqrt()); }
        let (p, dp) = phi(alpha);
        if p < 0.0 { au = alpha; }
        let ratio = p / dp;
        al = al.max(alpha - ratio);
        alpha -= (p + delta) * ratio / delta;
        if p.abs() < 0.01 * delta { break; }
    }
    let mut p = vdot(&suf.iter().zip(s).map(|(a, b)| a / (b * b + alpha)).collect::<Vec<_>>());
    let k = delta / norm(&p);
    p.iter_mut().for_each(|x| *x *= k);
    (p, alpha)
}

const LSQ_MESSAGES: [&str; 5] = ["The maximum number of function evaluations is exceeded.", "`gtol` termination condition is satisfied.",
    "`ftol` termination condition is satisfied.", "`xtol` termination condition is satisfied.",
    "Both `ftol` and `xtol` termination conditions are satisfied."];

fn lsq_out(x: Vec<f64>, status: usize) -> Out {
    Out { x, status: if status == 0 { Status::MaxIter } else { Status::Converged }, message: LSQ_MESSAGES[status].into() }
}

/// Levenberg-Marquardt, MINPACK lmder's outer iteration (scipy method="lm": factor 100, diag from
/// the Jacobian column norms, ftol = xtol = gtol = 1e-8, max_nfev = 100 n). The LM parameter for a
/// step of length delta is found by More's iteration on an SVD of J D^-1 (MINPACK uses a pivoted
/// QR for the same subproblem). Unbounded.
pub fn lm(f: &ResFn, x0: &[f64], max_nfev: Option<usize>) -> R<Out> {
    let n = x0.len();
    let mut x = x0.to_vec();
    let mut fv = f(&[x.clone()])?.remove(0);
    let m = fv.len();
    if m < n { return Ok(Out { x, status: Status::Failed, message: "Method 'lm' doesn't work when the number of residuals is less than the number of variables.".into() }); }
    if !fv.iter().all(|v| v.is_finite()) { return Ok(Out { x, status: Status::Failed, message: "Residuals are not finite in the initial point.".into() }); }
    let max_nfev = max_nfev.unwrap_or(100 * n);
    let (mut nfev, mut fnorm, mut par) = (1usize, norm(&fv), 0.0);
    let (mut diag, mut delta, mut xnorm) = (vec![0.0; n], 0.0, 0.0);
    let mut first = true;
    let info = 'outer: loop {
        let j = jacobian(f, &x, &fv, None)?;
        let acn: Vec<f64> = (0..n).map(|c| j.column(c).norm()).collect();
        if first {
            diag = acn.iter().map(|&a| if a == 0.0 { 1.0 } else { a }).collect();
            xnorm = norm(&(0..n).map(|i| diag[i] * x[i]).collect::<Vec<_>>());
            delta = if xnorm == 0.0 { 100.0 } else { 100.0 * xnorm };
        }
        let jtf: Vec<f64> = (0..n).map(|c| j.column(c).iter().zip(&fv).map(|(a, b)| a * b).sum()).collect();
        let gnorm = if fnorm == 0.0 { 0.0 } else { (0..n).filter(|&c| acn[c] != 0.0).map(|c| (jtf[c] / fnorm / acn[c]).abs()).fold(0.0, f64::max) };
        if gnorm <= 1e-8 { break 4; }
        for i in 0..n { diag[i] = diag[i].max(acn[i]); }
        let js = DMatrix::from_fn(m, n, |r, c| j[(r, c)] / diag[c]);
        let (u, s, vv) = svd(js);
        let uf: Vec<f64> = (0..n).map(|k| (0..m).map(|r| u[(r, k)] * fv[r]).sum()).collect();
        loop {
            let (p_h, a) = solve_tr(n, m, &uf, &s, &vv, delta, Some(par));
            par = a;
            let step: Vec<f64> = (0..n).map(|i| p_h[i] / diag[i]).collect();
            let pnorm = norm(&p_h);
            if first { delta = delta.min(pnorm); }
            let xn: Vec<f64> = (0..n).map(|i| x[i] + step[i]).collect();
            let f1 = f(&[xn.clone()])?.remove(0);
            nfev += 1;
            let fnorm1 = if f1.iter().all(|v| v.is_finite()) { norm(&f1) } else { f64::INFINITY };
            let actred = if 0.1 * fnorm1 < fnorm { 1.0 - (fnorm1 / fnorm).powi(2) } else { -1.0 };
            let jp = &j * nalgebra::DVector::from_column_slice(&step);
            let (t1, t2) = (jp.norm() / fnorm, par.sqrt() * pnorm / fnorm);
            let prered = t1 * t1 + t2 * t2 / 0.5;
            let dirder = -(t1 * t1 + t2 * t2);
            let ratio = if prered != 0.0 { actred / prered } else { 0.0 };
            if ratio <= 0.25 {
                let mut temp = if actred >= 0.0 { 0.5 } else { 0.5 * dirder / (dirder + 0.5 * actred) };
                if 0.1 * fnorm1 >= fnorm || temp < 0.1 { temp = 0.1; }
                delta = temp * delta.min(pnorm / 0.1);
                par /= temp;
            } else if par == 0.0 || ratio >= 0.75 {
                delta = pnorm / 0.5;
                par *= 0.5;
            }
            if ratio >= 1e-4 {
                x = xn;
                fv = f1;
                xnorm = norm(&(0..n).map(|i| diag[i] * x[i]).collect::<Vec<_>>());
                fnorm = fnorm1;
                first = false;
            }
            let ftol_ok = actred.abs() <= 1e-8 && prered <= 1e-8 && 0.5 * ratio <= 1.0;
            let xtol_ok = delta <= 1e-8 * xnorm;
            match (ftol_ok, xtol_ok) { (true, true) => break 'outer 3, (true, false) => break 'outer 1, (false, true) => break 'outer 2, _ => {} }
            if nfev >= max_nfev { break 'outer 5; }
            if actred.abs() <= EPS && prered <= EPS && 0.5 * ratio <= 1.0 { break 'outer 1; }
            if delta <= EPS * xnorm { break 'outer 2; }
            if ratio >= 1e-4 { break; }
        }
    };
    // MINPACK info -> least_squares status (scipy FROM_MINPACK_TO_COMMON)
    Ok(lsq_out(x, [0, 2, 3, 4, 1, 0][info]))
}

// ------------------------------------------------------------------ L-BFGS-B

/// L-BFGS-B (Byrd, Lu, Nocedal, Zhu): generalized Cauchy point on the projected-gradient path,
/// subspace minimization over the free variables, limited-memory BFGS (m = 10, formed densely:
/// fine for the few parameters of a fit), scipy's defaults (ftol 2.22e-9, pgtol 1e-5, maxiter and
/// maxfun 15000, maxls 20, forward-difference gradient with step 1e-8). The line search is a
/// strong-Wolfe bracketing/zoom search (c1 = 1e-3, c2 = 0.9) in place of Fortran's dcsrch.
pub fn lbfgsb(f: &CostFn, x0: &[f64], lb: &[f64], ub: &[f64], maxiter: Option<usize>) -> R<(Out, f64)> {
    let n = x0.len();
    let (maxiter, maxfun) = (maxiter.unwrap_or(15000), 15000usize);
    let mut x = x0.to_vec();
    clip(&mut x, lb, ub);
    let (mut fx, mut g) = cost_grad(f, &x, lb, ub)?;
    let mut nfev = n + 1;
    let mut mem: Vec<(Vec<f64>, Vec<f64>)> = vec![];
    let mut iter = 0;
    let done = |x: Vec<f64>, fx: f64, st: Status, msg: &str| Ok((Out { x, status: st, message: msg.into() }, fx));
    loop {
        let pg = (0..n).map(|i| ((x[i] - g[i]).clamp(lb[i], ub[i]) - x[i]).abs()).fold(0.0, f64::max);
        if pg <= 1e-5 { return done(x, fx, Status::Converged, "CONVERGENCE: NORM OF PROJECTED GRADIENT <= PGTOL"); }
        if iter >= maxiter { return done(x, fx, Status::MaxIter, "STOP: TOTAL NO. OF ITERATIONS REACHED LIMIT"); }
        // dense L-BFGS matrix: theta I updated with the stored pairs
        let mut b = DMatrix::<f64>::identity(n, n);
        if let Some((s, y)) = mem.last() { b *= dot(y, y) / dot(s, y); }
        for (s, y) in &mem {
            let sv = nalgebra::DVector::from_column_slice(s);
            let yv = nalgebra::DVector::from_column_slice(y);
            let bs = &b * &sv;
            b = &b - &bs * bs.transpose() / sv.dot(&bs) + &yv * yv.transpose() / yv.dot(&sv);
        }
        let bmul = |v: &[f64]| -> Vec<f64> { (&b * nalgebra::DVector::from_column_slice(v)).iter().copied().collect() };
        // generalized Cauchy point
        let tb: Vec<f64> = (0..n).map(|i| if g[i] < 0.0 { (x[i] - ub[i]) / g[i] } else if g[i] > 0.0 { (x[i] - lb[i]) / g[i] } else { f64::INFINITY }).collect();
        let mut dvec: Vec<f64> = (0..n).map(|i| if tb[i] > 0.0 { -g[i] } else { 0.0 }).collect();
        let mut order: Vec<usize> = (0..n).filter(|&i| tb[i] > 0.0 && tb[i].is_finite()).collect();
        order.sort_by(|a, c| tb[*a].total_cmp(&tb[*c]));
        let mut z = vec![0.0; n];
        let mut free = vec![true; n];
        for i in 0..n { if tb[i] <= 0.0 { free[i] = false; } }
        let (mut t_old, mut k) = (0.0, 0);
        loop {
            let bd = bmul(&dvec);
            let f1 = dot(&g, &dvec) + dot(&bmul(&z), &dvec);
            let f2 = dot(&dvec, &bd);
            if f1 >= 0.0 || f2 <= 0.0 || dvec.iter().all(|v| *v == 0.0) { break; }
            let dt_min = -f1 / f2;
            let next = order.get(k).map(|&i| tb[i]);
            match next {
                Some(tj) if dt_min >= tj - t_old => {
                    let dt = tj - t_old;
                    for i in 0..n { z[i] += dt * dvec[i]; }
                    while k < order.len() && tb[order[k]] == tj {
                        let i = order[k];
                        z[i] = if dvec[i] > 0.0 { ub[i] } else { lb[i] } - x[i];
                        dvec[i] = 0.0;
                        free[i] = false;
                        k += 1;
                    }
                    t_old = tj;
                }
                _ => { for i in 0..n { z[i] += dt_min * dvec[i]; } break; }
            }
        }
        let mut xc: Vec<f64> = (0..n).map(|i| x[i] + z[i]).collect();
        clip(&mut xc, lb, ub);
        // subspace minimization over the free variables
        let fr: Vec<usize> = (0..n).filter(|&i| free[i] && xc[i] > lb[i] && xc[i] < ub[i]).collect();
        let mut xbar = xc.clone();
        if !fr.is_empty() && !mem.is_empty() {
            let zc: Vec<f64> = (0..n).map(|i| xc[i] - x[i]).collect();
            let r = bmul(&zc);
            let bff = DMatrix::from_fn(fr.len(), fr.len(), |a, c| b[(fr[a], fr[c])]);
            let rhs = nalgebra::DVector::from_iterator(fr.len(), fr.iter().map(|&i| -(g[i] + r[i])));
            if let Some(du) = bff.lu().solve(&rhs) {
                let mut xs = xc.clone();
                for (a, &i) in fr.iter().enumerate() { xs[i] += du[a]; }
                let mut xp = xs.clone();
                clip(&mut xp, lb, ub);
                if (0..n).map(|i| (xp[i] - x[i]) * g[i]).sum::<f64>() < 0.0 { xbar = xp; } else {
                    let mut alpha: f64 = 1.0;
                    for (a, &i) in fr.iter().enumerate() {
                        if du[a] > 0.0 { alpha = alpha.min((ub[i] - xc[i]) / du[a]); } else if du[a] < 0.0 { alpha = alpha.min((lb[i] - xc[i]) / du[a]); }
                    }
                    for (a, &i) in fr.iter().enumerate() { xbar[i] = xc[i] + alpha * du[a]; }
                }
            }
        }
        let d: Vec<f64> = (0..n).map(|i| xbar[i] - x[i]).collect();
        let dphi0 = dot(&g, &d);
        if !(dphi0 < 0.0) {
            if mem.is_empty() { return done(x, fx, Status::Failed, "ABNORMAL_TERMINATION_IN_LNSRCH"); }
            mem.clear();
            continue;
        }
        let stpmax = (0..n).map(|i| if d[i] > 0.0 { (ub[i] - x[i]) / d[i] } else if d[i] < 0.0 { (lb[i] - x[i]) / d[i] } else { f64::INFINITY })
            .fold(f64::INFINITY, f64::min).max(1.0);
        let stpmax = if iter == 0 { 1.0 } else { stpmax.min(1e10) };
        let (ok, xn, fxn, gn, used) = wolfe(f, &x, &d, fx, dphi0, stpmax, lb, ub)?;
        nfev += used;
        if !ok {
            if mem.is_empty() { return done(x, fx, Status::Failed, "ABNORMAL_TERMINATION_IN_LNSRCH"); }
            mem.clear();
            continue;
        }
        iter += 1;
        let s: Vec<f64> = (0..n).map(|i| xn[i] - x[i]).collect();
        let y: Vec<f64> = (0..n).map(|i| gn[i] - g[i]).collect();
        if dot(&s, &y) > EPS * dot(&y, &y) {
            mem.push((s, y));
            if mem.len() > 10 { mem.remove(0); }
        }
        let rel = (fx - fxn) / fx.abs().max(fxn.abs()).max(1.0);
        x = xn; fx = fxn; g = gn;
        if rel <= 2.220446049250313e-09 { return done(x, fx, Status::Converged, "CONVERGENCE: RELATIVE REDUCTION OF F <= FACTR*EPSMCH"); }
        if nfev > maxfun { return done(x, fx, Status::MaxIter, "STOP: TOTAL NO. OF F,G EVALUATIONS EXCEEDS LIMIT"); }
    }
}

/// Strong-Wolfe line search on phi(a) = f(x + a d), a in (0, amax]; returns (ok, x, f, g, evals).
#[allow(clippy::too_many_arguments)]
fn wolfe(f: &CostFn, x: &[f64], d: &[f64], f0: f64, dphi0: f64, amax: f64, lb: &[f64], ub: &[f64]) -> R<(bool, Vec<f64>, f64, Vec<f64>, usize)> {
    let (c1, c2) = (1e-3, 0.9);
    let n = x.len();
    let mut used = 0;
    let mut eval = |a: f64| -> R<(Vec<f64>, f64, Vec<f64>, f64)> {
        let mut xa: Vec<f64> = (0..n).map(|i| x[i] + a * d[i]).collect();
        clip(&mut xa, lb, ub);
        let (fa, ga) = cost_grad(f, &xa, lb, ub)?;
        used += n + 1;
        let dp = dot(&ga, d);
        Ok((xa, fa, ga, dp))
    };
    let (mut a_prev, mut f_prev, mut dp_prev) = (0.0, f0, dphi0);
    let mut a = 1.0f64.min(amax);
    let mut best: Option<(Vec<f64>, f64, Vec<f64>)> = None;
    let mut bracket = None;
    for i in 0..20 {
        let (xa, fa, ga, dpa) = eval(a)?;
        if !fa.is_finite() || fa > f0 + c1 * a * dphi0 || (i > 0 && fa >= f_prev) { bracket = Some(((a_prev, f_prev, dp_prev), (a, fa, dpa))); break; }
        if dpa.abs() <= -c2 * dphi0 { return Ok((true, xa, fa, ga, used)); }
        best = Some((xa.clone(), fa, ga.clone()));
        if dpa >= 0.0 { bracket = Some(((a, fa, dpa), (a_prev, f_prev, dp_prev))); break; }
        if a >= amax { return Ok((true, xa, fa, ga, used)); }
        (a_prev, f_prev, dp_prev) = (a, fa, dpa);
        a = (2.0 * a).min(amax);
    }
    if let Some((mut lo, mut hi)) = bracket {
        for _ in 0..20 {
            // cubic interpolation, safeguarded inside the bracket; bisection otherwise
            let (a0, f0_, d0) = lo;
            let (a1, f1, d1) = hi;
            let d1_ = d0 + d1 - 3.0 * (f0_ - f1) / (a0 - a1);
            let disc = d1_ * d1_ - d0 * d1;
            let mut at = if disc >= 0.0 && f1.is_finite() {
                let d2 = (a1 - a0).signum() * disc.sqrt();
                a1 - (a1 - a0) * (d1 + d2 - d1_) / (d1 - d0 + 2.0 * d2)
            } else { f64::NAN };
            let (l, h) = (a0.min(a1), a0.max(a1));
            if !(at > l + 0.1 * (h - l) && at < h - 0.1 * (h - l)) { at = 0.5 * (a0 + a1); }
            let (xa, fa, ga, dpa) = eval(at)?;
            if !fa.is_finite() || fa > f0 + c1 * at * dphi0 || fa >= lo.1 { hi = (at, fa, dpa); } else {
                if dpa.abs() <= -c2 * dphi0 { return Ok((true, xa, fa, ga, used)); }
                best = Some((xa, fa, ga));
                if dpa * (hi.0 - lo.0) >= 0.0 { hi = lo; }
                lo = (at, fa, dpa);
            }
            if (hi.0 - lo.0).abs() < 1e-14 * lo.0.abs().max(1e-14) { break; }
        }
    }
    // no Wolfe point: accept the best sufficient-decrease point found, as dcsrch's warnings do
    Ok(match best { Some((xa, fa, ga)) if fa < f0 => (true, xa, fa, ga, used), _ => (false, x.to_vec(), f0, vec![], used) })
}

// ------------------------------------------------------------------ Nelder-Mead

/// scipy minimize(method="Nelder-Mead", bounds=...): standard coefficients (1, 2, 0.5, 0.5),
/// 5% initial simplex, xatol = fatol = 1e-4, maxiter = maxfun = 200 n (maxfun unlimited when
/// maxiter is given), points clipped to the bounds.
pub fn nelder(f: &CostFn, x0: &[f64], lb: &[f64], ub: &[f64], maxiter: Option<usize>) -> R<Out> {
    let n = x0.len();
    let (maxiter, maxfun) = match maxiter { Some(m) => (m, usize::MAX), None => (200 * n, 200 * n) };
    let mut x0 = x0.to_vec();
    clip(&mut x0, lb, ub);
    let mut sim = vec![x0.clone()];
    for k in 0..n {
        let mut y = x0.clone();
        y[k] = if y[k] != 0.0 { 1.05 * y[k] } else { 0.00025 };
        for i in 0..n { if y[i] > ub[i] { y[i] = 2.0 * ub[i] - y[i]; } }
        clip(&mut y, lb, ub);
        sim.push(y);
    }
    let mut fs = f(&sim)?;
    let mut fcalls = n + 1;
    let sort = |sim: &mut Vec<Vec<f64>>, fs: &mut Vec<f64>| {
        let mut idx: Vec<usize> = (0..fs.len()).collect();
        idx.sort_by(|a, b| fs[*a].total_cmp(&fs[*b]));
        *sim = idx.iter().map(|&i| sim[i].clone()).collect();
        *fs = idx.iter().map(|&i| fs[i]).collect();
    };
    sort(&mut sim, &mut fs);
    let mut iters = 1;
    let pt = |a: f64, xbar: &[f64], b: f64, w: &[f64]| { let mut p: Vec<f64> = (0..n).map(|i| a * xbar[i] + b * w[i]).collect(); clip(&mut p, lb, ub); p };
    while fcalls < maxfun && iters < maxiter {
        let xs = (1..=n).flat_map(|k| (0..n).map(move |i| (k, i))).map(|(k, i)| (sim[k][i] - sim[0][i]).abs()).fold(0.0, f64::max);
        let fd = (1..=n).map(|k| (fs[0] - fs[k]).abs()).fold(0.0, f64::max);
        if xs <= 1e-4 && fd <= 1e-4 { break; }
        let xbar: Vec<f64> = (0..n).map(|i| (0..n).map(|k| sim[k][i]).sum::<f64>() / n as f64).collect();
        let w = sim[n].clone();
        let xr = pt(2.0, &xbar, -1.0, &w);
        let fxr = f(&[xr.clone()])?[0];
        fcalls += 1;
        let mut shrink = false;
        if fxr < fs[0] {
            let xe = pt(3.0, &xbar, -2.0, &w);
            let fxe = f(&[xe.clone()])?[0];
            fcalls += 1;
            if fxe < fxr { sim[n] = xe; fs[n] = fxe; } else { sim[n] = xr; fs[n] = fxr; }
        } else if fxr < fs[n - 1] {
            sim[n] = xr; fs[n] = fxr;
        } else {
            let (xc, outside) = if fxr < fs[n] { (pt(1.5, &xbar, -0.5, &w), true) } else { (pt(0.5, &xbar, 0.5, &w), false) };
            let fxc = f(&[xc.clone()])?[0];
            fcalls += 1;
            if (outside && fxc <= fxr) || (!outside && fxc < fs[n]) { sim[n] = xc; fs[n] = fxc; } else { shrink = true; }
            if shrink {
                let pts: Vec<Vec<f64>> = (1..=n).map(|j| pt(0.5, &sim[0], 0.5, &sim[j])).collect();
                let fv = f(&pts)?;
                fcalls += n;
                for j in 1..=n { sim[j] = pts[j - 1].clone(); fs[j] = fv[j - 1]; }
            }
        }
        iters += 1;
        sort(&mut sim, &mut fs);
    }
    let (status, msg) = if fcalls >= maxfun { (Status::MaxIter, "Maximum number of function evaluations has been exceeded.") }
        else if iters >= maxiter { (Status::MaxIter, "Maximum number of iterations has been exceeded.") }
        else { (Status::Converged, "Optimization terminated successfully.") };
    Ok(Out { x: sim[0].clone(), status, message: msg.into() })
}

// ------------------------------------------------------------------ dual annealing

/// scipy dual_annealing: generalized simulated annealing (Tsallis visiting qv = 2.62, acceptance
/// qa = -5, initial temperature 5230, restart below 2e-5 of it) with L-BFGS-B local searches
/// (maxiter min(max(6 n, 100), 1000)), started from x0.
pub fn dual_annealing(f: &CostFn, x0: &[f64], lb: &[f64], ub: &[f64], seed: u64, maxiter: usize) -> R<Out> {
    let n = x0.len();
    let (qv, qa, t0) = (2.62f64, -5.0f64, 5230.0f64);
    let mut rng = Rng::new(seed);
    let range: Vec<f64> = (0..n).map(|i| ub[i] - lb[i]).collect();
    let f2 = ((4.0 - qv) * (qv - 1.0).ln()).exp();
    let f3 = ((2.0 - qv) * 2f64.ln() / (qv - 1.0)).exp();
    let f4p = std::f64::consts::PI.sqrt() * f2 / (f3 * (3.0 - qv));
    let f5 = 1.0 / (qv - 1.0) - 0.5;
    let f6 = std::f64::consts::PI * (1.0 - f5) / (std::f64::consts::PI * (1.0 - f5)).sin() / libm::tgamma(2.0 - f5);
    let visit_fn = |rng: &mut Rng, temp: f64| {
        let (x, y) = (rng.normal(), rng.normal());
        let fac1 = (temp.ln() / (qv - 1.0)).exp();
        let x = x * (-(qv - 1.0) * (f6 / (f4p * fac1)).ln() / (3.0 - qv)).exp();
        x / ((qv - 1.0) * y.abs().ln() / (3.0 - qv)).exp()
    };
    let wrap = |v: f64, i: usize| { let b = (v - lb[i]) % range[i] + range[i]; let mut r = b % range[i] + lb[i]; if (r - lb[i]).abs() < 1e-10 { r += 1e-10; } r };
    let one = |x: &[f64]| -> R<f64> { Ok(f(&[x.to_vec()])?[0]) };
    let ls_iter = (6 * n).clamp(100, 1000);
    let local = |x: &[f64], e: f64| -> R<(f64, Vec<f64>)> {
        let (o, fx) = lbfgsb(f, x, lb, ub, Some(ls_iter))?;
        let ok = o.x.iter().all(|v| v.is_finite()) && fx.is_finite() && (0..n).all(|i| o.x[i] >= lb[i] && o.x[i] <= ub[i]);
        Ok(if ok && fx < e { (fx, o.x) } else { (e, x.to_vec()) })
    };
    let mut cur = x0.to_vec();
    let mut ecur = one(&cur)?;
    let mut tries = 0;
    while !ecur.is_finite() && tries < 1000 { cur = (0..n).map(|i| lb[i] + rng.uniform() * range[i]).collect(); ecur = one(&cur)?; tries += 1; }
    let (mut xbest, mut ebest) = (cur.clone(), ecur);
    let t1 = ((qv - 1.0) * 2f64.ln()).exp() - 1.0;
    let mut iteration = 0;
    let (mut not_improved, mut not_improved_max) = (0usize, 1000usize);
    let (mut xmin, mut emin) = (cur.clone(), ecur);
    'outer: loop {
        for i in 0..maxiter {
            let s = i as f64 + 2.0;
            let temp = t0 * t1 / (((qv - 1.0) * s.ln()).exp() - 1.0);
            if iteration >= maxiter { break 'outer; }
            if temp < t0 * 2e-5 {
                cur = (0..n).map(|i| lb[i] + rng.uniform() * range[i]).collect();
                ecur = one(&cur)?;
                continue 'outer;
            }
            // strategy chain: 2 n visits, accept/reject
            let tstep = temp / (i as f64 + 1.0);
            not_improved += 1;
            let mut improved = i == 0;
            for j in 0..2 * n {
                let mut xv = cur.clone();
                if j < n {
                    for k in 0..n { let v = visit_fn(&mut rng, temp); xv[k] = cur[k] + v.clamp(-1e8, 1e8); xv[k] = wrap(xv[k], k); }
                } else {
                    let k = j - n;
                    xv[k] = wrap(cur[k] + visit_fn(&mut rng, temp).clamp(-1e8, 1e8), k);
                }
                let e = one(&xv)?;
                if e < ecur {
                    cur = xv.clone(); ecur = e;
                    if e < ebest { ebest = e; xbest = xv; improved = true; not_improved = 0; }
                } else {
                    let r = rng.uniform();
                    let pq = 1.0 - (1.0 - qa) * (e - ecur) / tstep;
                    let p = if pq <= 0.0 { 0.0 } else { (pq.ln() / (1.0 - qa)).exp() };
                    if r <= p { cur = xv; ecur = e; xmin = cur.clone(); }
                    if not_improved >= not_improved_max && (j == 0 || ecur < emin) { emin = ecur; xmin = cur.clone(); }
                }
            }
            // local search
            if improved {
                let (e, x) = local(&xbest, ebest)?;
                if e < ebest { not_improved = 0; ebest = e; xbest = x.clone(); cur = x; ecur = e; }
            }
            if not_improved >= not_improved_max {
                let (e, x) = local(&xmin, emin)?;
                xmin = x.clone(); emin = e;
                not_improved = 0;
                not_improved_max = n;
                if e < ebest { ebest = e; xbest = x.clone(); cur = x; ecur = e; }
            }
            iteration += 1;
        }
    }
    Ok(Out { x: xbest, status: Status::MaxIter, message: "Maximum number of iteration reached".into() })
}

#[cfg(test)]
mod tests {
    use super::*;
    // Rosenbrock-like residuals with a known minimum at (1, 1)
    fn res(p: &[Vec<f64>]) -> R<Vec<Vec<f64>>> { Ok(p.iter().map(|x| vec![10.0 * (x[1] - x[0] * x[0]), 1.0 - x[0]]).collect()) }
    fn cost(p: &[Vec<f64>]) -> R<Vec<f64>> { Ok(res(p)?.iter().map(|r| dot(r, r)).collect()) }
    const LB: [f64; 2] = [-2.0, -2.0];
    const UB: [f64; 2] = [2.0, 3.0];
    fn near(x: &[f64], tol: f64) -> bool { (x[0] - 1.0).abs() < tol && (x[1] - 1.0).abs() < tol }

    #[test]
    fn each_method_finds_the_rosenbrock_minimum() {
        let x0 = [-1.2, 1.0];
        let o = lm(&res, &x0, None).unwrap();
        assert!(near(&o.x, 1e-6) && o.status == Status::Converged, "{o:?}");
        let (o, _) = lbfgsb(&cost, &x0, &LB, &UB, None).unwrap();
        assert!(near(&o.x, 1e-3) && o.status == Status::Converged, "{o:?}");
        let o = nelder(&cost, &x0, &LB, &UB, None).unwrap();
        assert!(near(&o.x, 1e-2), "{o:?}");
        let o = dual_annealing(&cost, &x0, &LB, &UB, 1, 100).unwrap();
        assert!(near(&o.x, 1e-3), "{o:?}");
    }

    #[test]
    fn bounds_are_honoured() {
        // minimum outside the box: x0 <= 0.5 forces the bound
        let (lb, ub) = ([-2.0, -2.0], [0.5, 3.0]);
        let (o, _) = lbfgsb(&cost, &[-1.2, 1.0], &lb, &ub, None).unwrap();
        assert!((o.x[0] - 0.5).abs() < 1e-4 && o.x[0] <= 0.5, "{o:?}");
    }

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
