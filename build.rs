use std::{env, fmt::Write, fs, path::Path};

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/apple_gamepad.m");
        println!("cargo:rustc-link-lib=framework=GameController");
        println!("cargo:rustc-link-lib=framework=Foundation");
        cc::Build::new()
            .file("src/apple_gamepad.m")
            .flag("-fobjc-arc")
            .compile("retroport_apple_gamepad");
    }
    let out = env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR");
    let out = Path::new(&out);
    println!("cargo:rerun-if-changed=games");
    let files = retroport_catalogue::generate(Path::new("games"), &out.join("catalogue"))
        .expect("generate the bundled game catalogue");
    let mut file_table = String::from("&[\n");
    for path in files {
        writeln!(
            file_table,
            "    ({path:?}, include_bytes!(concat!(env!(\"OUT_DIR\"), \"/catalogue/v1/\", {path:?}))),"
        )
        .unwrap();
    }
    file_table.push_str("]\n");
    fs::write(out.join("catalogue_files.rs"), file_table).expect("write bundled file table");
}
