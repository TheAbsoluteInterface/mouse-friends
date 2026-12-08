use std::{env, fs, path::PathBuf};
fn main() {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("assets");
    println!("cargo:rerun-if-changed=assets");
    let mut files: Vec<_> = fs::read_dir(&root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "svg"))
        .collect();
    files.sort();
    let mut output = String::from("fn source(name:&str)->Option<&'static str>{match name {\n");
    for path in files {
        output.push_str(&format!(
            "{:?}=>Some(include_str!({:?})),\n",
            path.file_stem().unwrap().to_str().unwrap(),
            path
        ));
    }
    output.push_str("_=>None}}\n");
    fs::write(
        PathBuf::from(env::var("OUT_DIR").unwrap()).join("assets.rs"),
        output,
    )
    .unwrap();
}
