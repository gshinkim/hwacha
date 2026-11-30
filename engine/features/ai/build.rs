// Embeds assistant/ (agent definition + Skills) as `ASSISTANT: &[(relative path, text)]`.
use std::{env, fs, path::Path};

fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
    let mut entries: Vec<_> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            walk(&p, root, out);
        } else {
            let rel = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            out.push(format!("({rel:?}, include_str!({:?})),", p));
        }
    }
}

fn main() {
    let root = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("assistant");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut items = Vec::new();
    walk(&root, &root, &mut items);
    let src = format!("pub(crate) static ASSISTANT: &[(&str, &str)] = &[\n{}\n];\n", items.join("\n"));
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("assistant.rs"), src).unwrap();
}
