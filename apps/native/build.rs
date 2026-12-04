fn main() {
    slint_build::compile("ui/studio.slint").expect("compile native studio UI");
    // The commit every platform build was made from, shown next to the
    // version (Paul, 04.12.). Builds without a git checkout (the Mac payload)
    // pass LOCALTAKE_COMMIT explicitly.
    let commit = std::env::var("LOCALTAKE_COMMIT")
        .ok()
        .filter(|c| !c.trim().is_empty())
        .or_else(|| {
            std::process::Command::new("git")
                .args(["rev-parse", "--short=7", "HEAD"])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        })
        .unwrap_or_else(|| "unbekannt".into());
    println!("cargo:rustc-env=LOCALTAKE_COMMIT={commit}");
    println!("cargo:rerun-if-env-changed=LOCALTAKE_COMMIT");
    println!("cargo:rerun-if-changed=build.rs");
    for git in ["../../.git/HEAD", "../../.git/refs/heads", "../../.git/packed-refs"] {
        if std::path::Path::new(git).exists() {
            println!("cargo:rerun-if-changed={git}");
        }
    }
}
