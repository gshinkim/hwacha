# Contract: fix open GitHub issues (gshinkimchi/hwacha), 2026-12-01

## Scope
Every open issue at time of writing: #29 #30 #31 #32 #33 #34 #35 #37 #38 #39 #40.

## Rules for every agent
- Root cause first (systematic-debugging): reproduce or trace the flow before editing.
- Ponytail ultra: smallest diff that fixes the root cause. Reuse existing helpers. No new dependencies. No unrequested abstractions.
- Pure Rust + egui. No server, no Python, no browser libs. Numerics go through libroadrunner_nitro, never hand-rolled.
- Use `graphify query` / `graphify explain` before grepping. Run `graphify update .` after code changes.
- Stay inside the assigned domain. Do not touch files owned by another domain unless unavoidable; say so if you do.
- Work in an isolated git worktree. Commit as gshinkim, no Claude co-author trailer. Message references the issue (`Fixes #N`).
- Do not push. Do not close issues. Do not comment on GitHub.
- Done means: `cargo build` and `cargo test` pass for the touched crate, and each issue has one check (a test, or a stated manual repro that now behaves).

## Domains
| Agent | Issues | Main files |
|---|---|---|
| A plot | #34 variable selection bug, #31 fixed y-axis limits, #39 autoscale preference | app/src/panels.rs (plot), prefs |
| B sliders | #37 selector at top, #38 duplicate hints, #40 close-all button | app/src/panels.rs (sliders) |
| C stochastic | #30 toolbar order, #29 more stochastic controls | app/src/workspaces/stochastic.rs, app/src/app.rs toolbar |
| D input | #33 font size spin box, #35 error flashes on bad numeric input | app/src/app.rs, app/src/editor.rs, app/src/sim.rs |
| E nitro | #32 three CI test failures, fixes in hsauro/libroadrunner_nitro develop | libroadrunner_nitro, engine/Cargo.toml rev |

## Output per agent
Branch name, commit hash(es), per issue: root cause, fix, check. Anything left undone and why.

## Integration (coordinator)
Merge branches into main, resolve conflicts, full `cargo build` + `cargo test` in app/ and engine/, `graphify update .`.
