fn main() {
    // A local build has no release run number: take the version the commits give (scripts/next-version.sh) with
    // build 0, so Settings > About does not say 0.2.0 while the releases are far past it. The release workflow
    // sets VIZAMBA_VERSION itself and wins.
    println!("cargo:rerun-if-env-changed=VIZAMBA_VERSION");
    println!("cargo:rerun-if-changed=../../.git/HEAD");
    println!("cargo:rerun-if-changed=../../.git/refs/heads");
    if std::env::var_os("VIZAMBA_VERSION").is_none() {
        let out = std::process::Command::new("bash").arg("scripts/next-version.sh").arg("0").current_dir("../..").output();
        if let Ok(out) = out {
            let version = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if out.status.success() && !version.is_empty() {
                println!("cargo:rustc-env=VIZAMBA_VERSION={version}");
            }
        }
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("../../packaging/windows/vizamba.ico");
        resource.set("ProductName", "Vizamba");
        resource.set("FileDescription", "Vizamba");
        resource.compile().expect("the Windows resources could not be written");
    }
}
