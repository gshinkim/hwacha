// NITRO_VERSION: the roadrunner_nitro version Cargo.lock pins (About box). The engine has no version call yet.
fn main() {
    println!("cargo:rerun-if-changed=Cargo.lock");
    let lock = std::fs::read_to_string("Cargo.lock").unwrap_or_default();
    let v = lock.split("[[package]]").find(|p| p.contains("name = \"roadrunner_nitro\""))
        .and_then(|p| p.lines().find_map(|l| l.strip_prefix("version = \"")?.strip_suffix('"')))
        .unwrap_or("unknown");
    println!("cargo:rustc-env=NITRO_VERSION={v}");
}
