//! Gives the Windows program its icon. GPUI shows the icon with the number 1 in the window too.

fn main() {
    println!("cargo:rerun-if-changed=windows/codez.rc");
    println!("cargo:rerun-if-changed=assets/icons/Codez.ico");
    #[cfg(windows)]
    embed_resource::compile("windows/codez.rc", embed_resource::NONE).manifest_optional().unwrap();
}
