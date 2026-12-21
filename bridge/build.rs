//! Feature "romsim": compiles the ROM link layer (rom/src/link/*.c) and the host
//! simulator (rom/link-host/sim.c) with the system C compiler into a static
//! library. No `cc` crate: plain `cc`/`ar` (clang on macOS, gcc/clang elsewhere).
use std::path::PathBuf;
use std::process::Command;

fn main() {
    if std::env::var_os("CARGO_FEATURE_ROMTEXT").is_some() {
        romtext();
    }
    if std::env::var_os("CARGO_FEATURE_ROMSIM").is_none() {
        return;
    }
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("..");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let cc = std::env::var("CC").unwrap_or_else(|_| "cc".into());
    let srcs = [
        "rom/src/link/crc16.c",
        "rom/src/link/word.iwram.c",
        "rom/src/link/packet.c",
        "rom/src/link/session.c",
        "rom/link-host/sim.c",
    ];
    println!("cargo:rerun-if-env-changed=LBA_SIM_CFLAGS");
    let mut objs = vec![];
    for s in srcs {
        let src = root.join(s);
        println!("cargo:rerun-if-changed={}", src.display());
        let obj = out.join(format!("{}.o", s.replace('/', "_")));
        let st = Command::new(&cc)
            .args(["-std=c11", "-O2", "-g", "-Wall", "-Wextra", "-fPIC", "-DLBA_HOST_SIM", "-x", "c", "-c"])
            .args(std::env::var("LBA_SIM_CFLAGS").ok().as_deref().map(|f| f.split_whitespace().map(String::from).collect::<Vec<_>>()).unwrap_or_default())
            .arg("-I").arg(root.join("rom/src"))
            .arg("-I").arg(root.join("rom/link-host"))
            .arg(&src)
            .arg("-o").arg(&obj)
            .status()
            .unwrap_or_else(|e| no_cc(&cc, "romsim", e));
        assert!(st.success(), "compile {s}");
        objs.push(obj);
    }
    for h in ["rom/src/link/link.h", "rom/src/link/link_internal.h", "rom/src/link/lba_proto.h", "rom/src/link/spi32.h", "rom/link-host/sim.h"] {
        println!("cargo:rerun-if-changed={}", root.join(h).display());
    }
    let lib = out.join("libromlink.a");
    let _ = std::fs::remove_file(&lib);
    let st = Command::new("ar").arg("crs").arg(&lib).args(&objs).status().unwrap_or_else(|e| no_cc("ar", "romsim/romtext", e));
    assert!(st.success());
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=romlink");
}

/// Feature "romtext": the ROM text code (rom/src/text + rom/gen fonts) compiled for the
/// host with shim headers (rom/text-host). Used by the T4 wrap-equivalence tests and by
/// `examples/dump_font_metrics.rs`, which writes bridge/assets/font_metrics.bin.
fn romtext() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("..");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let cc = std::env::var("CC").unwrap_or_else(|_| "cc".into());
    let srcs = [
        "rom/src/text/utf8.c", "rom/src/text/glyph_lookup.iwram.c", "rom/src/text/kinsoku.c", "rom/src/text/text.c",
        "rom/gen/font_tables.c", "rom/gen/font_g7.c", "rom/gen/font_g9.c", "rom/gen/font_g11.c",
        "rom/gen/font_mono7.c", "rom/gen/font_mono9.c", "rom/src/text/ime.c", "rom/text-host/text_host.c",
        "rom/src/core/sound.c", "rom/src/core/mixer.iwram.c", "rom/gen/music_data.c",
    ];
    let mut objs = vec![];
    for s in srcs {
        let src = root.join(s);
        println!("cargo:rerun-if-changed={}", src.display());
        let obj = out.join(format!("t_{}.o", s.replace('/', "_")));
        let st = Command::new(&cc)
            .args(["-std=gnu11", "-O2", "-w", "-fPIC", "-DLBA_HOST_TEXT", "-x", "c", "-c"])
            .arg("-I").arg(root.join("rom/text-host"))
            .arg("-I").arg(root.join("rom/src"))
            .arg("-I").arg(root.join("rom/gen"))
            .arg(&src).arg("-o").arg(&obj)
            .status().unwrap_or_else(|e| no_cc(&cc, "romtext", e));
        assert!(st.success(), "compile {s}");
        objs.push(obj);
    }
    for h in ["rom/src/text/font.h", "rom/gen/font_gen.h", "rom/text-host/tonc_types.h", "rom/src/core/sound.h", "rom/src/core/mixer.h", "rom/gen/music_data.h"] {
        println!("cargo:rerun-if-changed={}", root.join(h).display());
    }
    let lib = out.join("libromtext.a");
    let _ = std::fs::remove_file(&lib);
    let st = Command::new("ar").arg("crs").arg(&lib).args(&objs).status().unwrap_or_else(|e| no_cc("ar", "romsim/romtext", e));
    assert!(st.success());
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=romtext");
}

/// A missing C toolchain is the usual reason romsim/romtext fail (e.g. Windows with only
/// MSVC: build.rs calls gcc/clang-style `cc` and `ar`). Say so instead of a bare panic.
fn no_cc(tool: &str, feature: &str, e: std::io::Error) -> std::process::ExitStatus {
    panic!(
        "\n\nfeature `{feature}` needs a gcc/clang-compatible C compiler and `ar` on PATH, but `{tool}` could not be run ({e}).\n\
         - macOS: xcode-select --install;  Linux: install gcc or clang + binutils\n\
         - Windows: install LLVM/clang (e.g. the Visual Studio \"C++ Clang tools for Windows\" component) and set\n\
           CC=clang and put llvm-ar on PATH as `ar`, or run these tests in Docker (see docs/m7/windows-checklist.md)\n\
         - or build without --features {feature}\n"
    )
}