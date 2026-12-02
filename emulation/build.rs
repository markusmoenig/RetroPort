use std::{env, fmt::Write, fs, path::Path};

fn main() {
    let core_version = "1.0.5";
    let source = Path::new("../cores/sameboy");
    let out = env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR");
    let out = Path::new(&out);
    let boot_source = out.join("sameboy_boot.c");

    println!("cargo:rerun-if-changed={}", source.display());
    println!("cargo:rustc-env=SAMEBOY_VERSION={core_version}");

    // Produce the same byte arrays as upstream's libretro/Makefile.
    let mut boot_arrays = String::new();
    for model in ["agb", "cgb", "cgb0", "dmg", "mgb", "sgb", "sgb2"] {
        let name = format!("{model}_boot");
        let bytes = fs::read(source.join("boot").join(format!("{name}.bin")))
            .expect("bundled SameBoy boot ROM");
        writeln!(boot_arrays, "const unsigned char {name}[] = {{").unwrap();
        for row in bytes.chunks(16) {
            for byte in row {
                write!(boot_arrays, "0x{byte:02x}, ").unwrap();
            }
            boot_arrays.push('\n');
        }
        writeln!(
            boot_arrays,
            "}};\nconst unsigned {name}_length = sizeof({name});"
        )
        .unwrap();
    }
    fs::write(&boot_source, boot_arrays).expect("write generated boot ROM arrays");

    // Match the Libretro core's source list and configuration in Makefile.common.
    let mut build = cc::Build::new();
    build
        .include(source)
        .std("gnu11")
        .opt_level(2)
        .warnings(false)
        .define("__LIBRETRO__", None)
        .define("GB_INTERNAL", None)
        .define("GB_VERSION", format!("\"{core_version}\"").as_str())
        .define("GB_COPYRIGHT_YEAR", "\"2026\"")
        .define("GB_DISABLE_TIMEKEEPING", None)
        .define("GB_DISABLE_REWIND", None)
        .define("GB_DISABLE_DEBUGGER", None)
        .define("GB_DISABLE_CHEATS", None)
        .file(source.join("libretro/libretro.c"))
        .file(boot_source);
    for name in [
        "gb",
        "sgb",
        "apu",
        "memory",
        "mbc",
        "timing",
        "display",
        "camera",
        "sm83_cpu",
        "joypad",
        "save_state",
        "random",
        "rumble",
    ] {
        build.file(source.join("Core").join(format!("{name}.c")));
    }
    println!("cargo:rerun-if-changed=src/libretro_log.c");
    build.file("src/libretro_log.c");
    build.compile("sameboy_libretro");
}
