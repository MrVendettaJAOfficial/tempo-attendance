// Builds a table of the files in `dist/` so the server can serve the web
// interface from inside the exe. If `dist/` is missing, the table is empty and
// the build still works; the dev server then serves the interface instead.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn collect(dir: &Path, base: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, base, out);
        } else if path.is_file() {
            if let Ok(rel) = path.strip_prefix(base) {
                let key = rel
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push((key, path));
            }
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=dist");
    println!("cargo:rerun-if-changed=build.rs");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let dist = manifest_dir.join("dist");
    let mut files = Vec::new();
    collect(&dist, &dist, &mut files);
    files.sort();

    let mut code = String::from(
        "pub fn embedded_file(path: &str) -> Option<&'static [u8]> {\n    match path {\n",
    );
    for (key, path) in &files {
        println!("cargo:rerun-if-changed={}", path.display());
        code.push_str(&format!(
            "        {key:?} => Some(include_bytes!({:?})),\n",
            path.display().to_string()
        ));
    }
    code.push_str("        _ => None,\n    }\n}\n");

    let out_path = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"))
        .join("embedded_assets.rs");
    fs::write(out_path, code).expect("write embedded_assets.rs");
}
