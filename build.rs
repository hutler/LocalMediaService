fn main() {
    // The server and the embedded TV app can have different release numbers.
    println!("cargo:rerun-if-changed=android/AndroidManifest.xml");
    let manifest = include_str!("android/AndroidManifest.xml");
    for (attr, key) in [("versionCode", "TV_CODE"), ("versionName", "TV_VERSION")] {
        let (_, rest) = manifest.split_once(&format!("android:{attr}=\"")).unwrap();
        let (value, _) = rest.split_once('"').unwrap();
        println!("cargo:rustc-env={key}={value}");
    }
    #[cfg(windows)]
    windows_resources();
}

#[cfg(windows)]
fn windows_resources() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.ico");
    println!("cargo:rerun-if-changed=app.manifest");
    embed_resource::compile("app.rc", embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
