//! Menanam ikon dan nama aplikasi ke exe.
fn main() {
    println!("cargo:rerun-if-changed=src/ikon.rc");
    println!("cargo:rerun-if-changed=src/ikon.ico");
    let o = format!("{}/ikon.o", std::env::var("OUT_DIR").unwrap());
    let s = std::process::Command::new("windres").args(["-I", "src", "src/ikon.rc", "-O", "coff", "-o", &o]).status().expect("windres (MSYS2) tidak ditemukan");
    assert!(s.success(), "windres gagal");
    println!("cargo:rustc-link-arg-bins={o}");
}
