// The desktop executable and Android library compile the same application.
// No duplicate room, filesystem or media state is introduced by the entry point.
#[cfg(target_os = "android")]
#[path = "main.rs"]
mod client;

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    client::android_main(app);
}
