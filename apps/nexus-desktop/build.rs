fn main() {
    println!("cargo:rerun-if-changed=../../assets/icons/nexus.ico");
    println!("cargo:rerun-if-changed=app.rc");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("app.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("Compile application icon");
    }
}
