//! Lists the vendored Phosphor regular icons (`fc-app/assets/icons/regular/*.svg`) as a table compiled into
//! fc-core (`kinds/icon.rs`), so an icon item can be checked, searched and exported without file access.

use std::fmt::Write;
use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"));
    let dir = manifest.join("../fc-app/assets/icons/regular");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut names: Vec<(String, PathBuf)> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|extension| extension == "svg"))
                .filter_map(|path| Some((path.file_stem()?.to_str()?.to_owned(), path.clone())))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    let mut table = String::from("/// Phosphor regular icons: slug and SVG file, sorted by slug.\n");
    table.push_str("pub static PHOSPHOR_REGULAR: &[(&str, &str)] = &[\n");
    for (name, path) in &names {
        let path = path.canonicalize().unwrap_or_else(|_| path.clone());
        let _ = writeln!(table, "    ({name:?}, include_str!({:?})),", path.display().to_string());
    }
    table.push_str("];\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("phosphor_icons.rs");
    std::fs::write(out, table).expect("OUT_DIR is writable");
}
