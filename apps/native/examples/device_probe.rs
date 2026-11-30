// Read-only native inventory probe. It never activates a device/media source.
// Output excludes opaque identities and friendly names; no profile or files.
#[path = "../src/devices.rs"]
#[allow(dead_code)]
mod devices;
use devices::Kind;
use std::sync::atomic::AtomicBool;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if !devices::supported() {
        return Err("device inventory adapter unavailable".into());
    }
    let list = std::thread::Builder::new()
        .name("device-probe".into())
        .spawn(|| devices::query(&AtomicBool::new(false)))?
        .join()
        .map_err(|_| "device query thread failed")?;
    println!(
        "inputs={} outputs={} cameras={} group_issues={}",
        list.count(Kind::Input),
        list.count(Kind::Output),
        list.count(Kind::Camera),
        list.issues.len()
    );
    for kind in [Kind::Input, Kind::Output] {
        for (index, device) in list.devices.iter().filter(|d| d.kind == kind).enumerate() {
            println!(
                "{} #{} default={} format={} issue={}",
                kind.label(),
                index + 1,
                device.is_default,
                device
                    .audio_format
                    .map(|f| f.to_string())
                    .unwrap_or_else(|| "unconfirmed".into()),
                device.issue.is_some()
            );
        }
    }
    for issue in &list.issues {
        println!("{issue}");
    }
    println!("metadata_only=true sources_activated=false camera_formats_confirmed=false");
    if !list.issues.is_empty() {
        return Err("inventory incomplete; inspect sanitized issues above".into());
    }
    Ok(())
}
