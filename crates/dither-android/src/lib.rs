//! `libdither_forge.so`, loaded by the APK's NativeActivity (see `android/`). Empty on
//! other platforms. Build: `cargo ndk -t arm64-v8a build -p dither-android --release`.

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: android_activity::AndroidApp) {
    dither_app::android::run(app);
}
