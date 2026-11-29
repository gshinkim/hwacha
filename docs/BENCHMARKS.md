# Benchmarks: RoadRunner Nitro vs libRoadRunner

Run on 2026-11-28 with `python3 -I tests/bench_engine.py --models tests/bench_models --n 3 --jobs 4`.
Models come from `tests/gen_bench_models.py`: branched Michaelis-Menten networks with end-product feedback (two models at 250 species, two at 500, one at 1000). Raw output: [bench_large_raw.txt](bench_large_raw.txt).

Hardware: Apple M5 Pro (18 cores), 48 GB RAM, macOS 26.6.2, Python 3.14.7. Engines: libRoadRunner C API 2.9.2 (the one bundled with Iridium v1.0.1), Nitro C API 0.1.0, and libroadrunner 2.11.0 inside tellurium_nitro for the Python rows. Medians of 3 runs, 4 benchmark processes at a time while other work was running on the machine, so the absolute times are noisy. Both engines shared the same machine load.

## C API (what Iridium calls)

| Model | Load | Time course 0–100, 1000 pts | 100 × (reset + simulate) | Steady state |
|---|---|---|---|---|
| 250 species (#1) | 26 → 11 ms (2.3×) | 13.1 → 2.0 ms (6.6×) | 1.25 s → 147 ms (8.5×) | 5.83 s → 0.55 ms |
| 250 species (#2) | 27 → 12 ms (2.2×) | 15.8 → 2.0 ms (7.9×) | 1.44 s → 160 ms (9.0×) | 6.15 s → 0.60 ms |
| 500 species (#1) | 67 → 35 ms (1.9×) | 68.1 → 3.9 ms (17×) | 5.66 s → 380 ms (15×) | 19.1 s → 2.3 ms |
| 500 species (#2) | 76 → 45 ms (1.7×) | 76.4 → 4.7 ms (16×) | 7.17 s → 408 ms (18×) | 22.7 s → 2.9 ms |
| 1000 species | 202 → 129 ms (1.6×) | 245 → 8.9 ms (28×) | 24.6 s → 730 ms (34×) | 78.3 s → 10.2 ms |

Time courses agree with libRoadRunner 2.9.2 to a relative error of about 1e-5. Steady states agree to between 1e-6 and 1e-11.

## What did not go well (read this before quoting the numbers)

- **libRoadRunner timed out in every run** (600 s per engine and model), during the matrix phases: Jacobian, elasticities and control coefficients. On the 250-species model its Jacobian took 48.6 s against Nitro's 0.14 ms. Those "speedups" mostly measure how slow libRoadRunner's matrix calls are on these models, not a fair head-to-head.
- **The huge steady-state speedups (thousands ×) partly reflect solver behaviour.** libRoadRunner's steady-state solver took seconds to minutes on these networks. Treat them as "Nitro's Newton converges fast here", not as a general factor.
- **Python layer, Nitro (turbo) mode:**
  - Steady state failed on the 500- and 1000-species models with an internal error (`index N is out of bounds for axis 0`). Cause: the installed tellurium_nitro treats a `const` species (constant, not boundary, such as `X0` here) as floating, while libroadrunner treats it as boundary. So the species lists disagreed when steady state fell back to libroadrunner. Fixed upstream in tellurium-nitro (commit d4a8d838, not yet installed). Hwacha's server now marks constant species as boundary before loading. With that change, steady state takes about 3 ms (500 species) and 17 ms (1000 species), with residual about 1e-15 (single runs, 2026-11-28).
  - Strict mode reported "Rust Newton found no steady state" on the same models.
  - On the 250-species models, the Python-level steady states disagree with libroadrunner 2.11 (relative difference 1.0). Not yet explained.
- **Time-course disagreement:** Nitro agrees with libRoadRunner 2.9.2, but differs from libroadrunner 2.11 by a relative 18–20. The likely cause is the two versions' default selections or tolerances, but this has not been confirmed.
- **Model loading through Python is slower with Nitro** (0.6–0.9×), because of compiling. C-level loading is faster.

## Summary

For the simulations Hwacha runs most (repeated time courses for sliders and fitting), Nitro was 7–34× faster on 250–1000-species networks and gave the same answers as Iridium's own libRoadRunner. Steady state through the C API was far faster and agreed. The Python-level steady-state bug on large models is worked around in Hwacha's server (see above).
