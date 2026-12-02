use std::{env, fmt::Write, fs, path::Path};

fn main() {
    let out = env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR");
    let out = Path::new(&out);
    let games = Path::new("../../games");
    println!("cargo:rerun-if-changed={}", games.display());
    let files = retroport_catalogue::generate(games, &out.join("catalogue"))
        .expect("Prepare the Apple catalogue");
    let mut table = String::from("&[\n");
    let device = matches!(
        env::var("TARGET").as_deref(),
        Ok("aarch64-apple-ios" | "aarch64-apple-tvos")
    );
    for path in files {
        if device || path.starts_with("artwork/") || path.ends_with(".gb") || path.ends_with(".gbc")
        {
            writeln!(table, "({path:?}, include_bytes!(concat!(env!(\"OUT_DIR\"), \"/catalogue/v1/\", {path:?}))),")
                .unwrap();
        }
    }
    table.push_str("]\n");
    fs::write(out.join("catalogue_files.rs"), table).expect("Write the Apple catalogue file table");
}
