fn main() {
    println!("cargo:rustc-check-cfg=cfg(nexus_payload)");
    println!("cargo:rustc-check-cfg=cfg(nexus_uninstall)");
    println!("cargo:rerun-if-env-changed=NEXUS_UNINSTALL_ONLY");
    if std::env::var_os("NEXUS_UNINSTALL_ONLY").is_some() {
        println!("cargo:rustc-cfg=nexus_uninstall");
    }
    println!("cargo:rerun-if-env-changed=NEXUS_SETUP_ENGINE");
    if let Some(path) = std::env::var_os("NEXUS_SETUP_ENGINE") {
        println!("cargo:rustc-cfg=nexus_payload");
        println!(
            "cargo:rerun-if-changed={}",
            std::path::Path::new(&path).display()
        );
    }
    println!("cargo:rerun-if-changed=installer.rc");
    println!("cargo:rerun-if-changed=installer.manifest");
    println!("cargo:rerun-if-changed=../../assets/icons/nexus.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("installer.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("Compile installer resources");
    }
}
