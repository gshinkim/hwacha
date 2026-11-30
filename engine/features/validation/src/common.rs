//! Helpers shared by the validation tools.
use serde_json::{json, Value};

/// Python's `format(v, ".{p}g")` (also `{v:g}` with p = 6), so messages read the same as the old server's.
pub fn g(v: f64, p: usize) -> String {
    if v.is_nan() { return "nan".into(); }
    if v.is_infinite() { return if v > 0.0 { "inf".into() } else { "-inf".into() }; }
    let p = p.max(1);
    if v == 0.0 { return if v.is_sign_negative() { "-0".into() } else { "0".into() }; }
    let sci = format!("{:.*e}", p - 1, v); // rounding decides the exponent, as in C's %g
    let (mant, exp) = sci.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let trim = |s: &str| if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s.to_string() };
    if exp < -4 || exp >= p as i32 {
        format!("{}e{}{:02}", trim(mant), if exp < 0 { '-' } else { '+' }, exp.abs())
    } else {
        trim(&format!("{:.*}", (p as i32 - 1 - exp).max(0) as usize, v))
    }
}

/// One finding of a Report.
pub fn finding(severity: &str, message: impl Into<String>, place: Option<String>, evidence: Value) -> Value {
    json!({"severity": severity, "message": message.into(), "where": place, "evidence": evidence})
}

/// Counts of findings by severity: (errors, warnings, infos).
pub fn counts(findings: &[Value]) -> (usize, usize, usize) {
    let n = |s: &str| findings.iter().filter(|f| f["severity"] == s).count();
    (n("error"), n("warning"), n("info"))
}

#[test]
fn g_matches_python() {
    for (v, p, s) in [(0.5, 6, "0.5"), (1e-5, 6, "1e-05"), (123456789.0, 6, "1.23457e+08"), (2.0, 12, "2"),
                      (-1.0, 6, "-1"), (0.0001, 3, "0.0001"), (999999.5, 6, "1e+06"), (1e300, 2, "1e+300"), (12.5, 2, "12")] {
        assert_eq!(g(v, p), s, "{v} {p}");
    }
}

/// The user-writable data folder (as server/user_paths.py): macOS ~/Library/Application Support/Hwacha,
/// Windows %LOCALAPPDATA%\Hwacha, else $XDG_DATA_HOME/Hwacha or ~/.local/share/Hwacha.
pub fn data_dir() -> std::path::PathBuf {
    use std::path::PathBuf;
    let home = PathBuf::from(std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).unwrap_or_default());
    if cfg!(target_os = "macos") { return home.join("Library/Application Support/Hwacha"); }
    if cfg!(windows) {
        return std::env::var_os("LOCALAPPDATA").map_or_else(|| home.join("AppData").join("Local"), PathBuf::from).join("Hwacha");
    }
    let xdg = PathBuf::from(std::env::var_os("XDG_DATA_HOME").unwrap_or_default());
    (if xdg.is_absolute() { xdg } else { home.join(".local/share") }).join("Hwacha")
}
