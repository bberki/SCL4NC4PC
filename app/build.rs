fn main() {
    slint_build::compile("ui/flyout.slint").expect("failed to compile ui/flyout.slint");
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=assets/logo.ico");
    embed_resource::compile("app.rc", embed_resource::NONE)
        .manifest_optional()
        .expect("failed to embed app.rc");
}
