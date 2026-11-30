//! ChronoCell: is a composite of staggered measurements a state the model can occupy? NOT PORTED.
//!
//! server/features/val_chronocell.py is a thin adapter around the external ChronoCell packages
//! ($HWACHA_DAVIDSON/chronocell/packages: chronocell_core + chronocell_optimization, ~3,300 lines). The part
//! `analyze()` actually runs is most of them: its own SBML reader and MathML compiler, scipy `solve_ivp`
//! with dense output, `CubicSpline`/`PchipInterpolator`, bounded multi-start `least_squares` (TRF), bounded
//! `minimize(method="Powell")` for the TRI metric, an SVD null space plus `linprog` for the conservation
//! certificate, a bootstrap significance gate on numpy's RNG, and the pre-registered thresholds that turn
//! all of that into consistent / inconsistent / inconclusive. Its verdicts depend on those solvers'
//! exact behaviour (iteration paths, stopping rules, the random stream), so a re-implementation would be
//! a different tool, not a port. Until it is ported faithfully, `run` returns an "error" Report saying so.
use hwacha_engine::{Ctx, Error};
use serde_json::{json, Value};

pub const TOOL: crate::Tool = crate::Tool {
    id: "chronocell", name: "ChronoCell",
    question: "Could these staggered, timestamped measurements describe one state the model can actually reach?",
    inputs: &["model", "data"], status: "prototype", ported: false,
};

const WHY: &str = "ChronoCell is not available in this build: it depends on the external ChronoCell Python packages \
(scipy solve_ivp, bounded least_squares and Powell fits, a bootstrap gate) that have not been ported to Rust.";

pub fn run(_ctx: &Ctx, _payload: &Value) -> Result<Value, Error> {
    Ok(json!({"tool": "chronocell", "verdict": "error", "summary": WHY,
              "findings": [{"severity": "error", "message": WHY, "where": null, "evidence": {}}],
              "limitations": [], "runtimeSec": 0.0}))
}
