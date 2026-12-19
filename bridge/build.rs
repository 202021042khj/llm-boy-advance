//! Feature "romsim": compiles the ROM link layer (rom/src/link/*.c) and the host
//! simulator (rom/link-host/sim.c) with the system C compiler into a static
//! library. No `cc` crate: plain `cc`/`ar` (clang on macOS, gcc/clang elsewhere).
use std::path::PathBuf;
use std::process::Command;

fn main() {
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
            .expect("run C compiler");
        assert!(st.success(), "compile {s}");
        objs.push(obj);
    }
    for h in ["rom/src/link/link.h", "rom/src/link/link_internal.h", "rom/src/link/lba_proto.h", "rom/src/link/spi32.h", "rom/link-host/sim.h"] {
        println!("cargo:rerun-if-changed={}", root.join(h).display());
    }
    let lib = out.join("libromlink.a");
    let _ = std::fs::remove_file(&lib);
    let st = Command::new("ar").arg("crs").arg(&lib).args(&objs).status().expect("run ar");
    assert!(st.success());
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=romlink");
}
