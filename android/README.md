# Android app

`MainActivity` (a `NativeActivity`) loads `libdither_forge.so`, built from
`crates/dither-android`, which runs the same egui app as the desktop. The Java side only
adds what NativeActivity lacks: the system file picker and the shared folders (see
`crates/dither-app/src/android.rs`).

Build (needs the Android SDK, NDK, JDK 17, Gradle 8.9+ and `cargo install cargo-ndk`):

```sh
rustup target add aarch64-linux-android
cargo ndk -t arm64-v8a -o android/app/src/main/jniLibs build -p dither-android --release
cd android && gradle assembleRelease   # app/build/outputs/apk/release/app-release.apk
```

Signing: set `DITHER_FORGE_KEYSTORE` (path of a .jks) and `DITHER_FORGE_KEYSTORE_PASSWORD`
(alias `dither-forge`, or `DITHER_FORGE_KEY_ALIAS`); without them the debug key is used.
CI takes the key from the `ANDROID_KEYSTORE_B64` and `ANDROID_KEYSTORE_PASSWORD` secrets.

Logs: `adb logcat -s DitherForge`.
