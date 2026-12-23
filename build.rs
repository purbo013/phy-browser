use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/WebView2Loader.dll");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/phybrowser.rc");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());

    // 1. Copy WebView2Loader.dll next to the built executable
    let dll_src = manifest_dir.join("assets").join("WebView2Loader.dll");
    if dll_src.exists() {
        let mut target_dir = out_dir.clone();
        for _ in 0..3 {
            target_dir.pop();
        }
        let _ = fs::copy(&dll_src, target_dir.join("WebView2Loader.dll"));
    }

    // 2. Embed Windows executable icon (.ico) via windres (GNU toolchain)
    let rc_path = manifest_dir.join("assets").join("phybrowser.rc");
    let ico_path = manifest_dir.join("assets").join("icon.ico");
    if rc_path.exists() && ico_path.exists() {
        let res_obj = out_dir.join("phybrowser_res.o");
        let status = Command::new("windres")
            .arg(&rc_path)
            .arg("-O")
            .arg("coff")
            .arg("-o")
            .arg(&res_obj)
            .current_dir(manifest_dir.join("assets"))
            .status();

        if let Ok(s) = status {
            if s.success() {
                println!("cargo:rustc-link-arg={}", res_obj.display());
            }
        }
    }
}
