#!/bin/sh
# Installs the APK on the running emulator, starts it, and reports whether it is still
# alive, with its log and screenshots as a phone, an upright tablet and a landscape
# tablet (base64 between markers, so they can be read from the job log).
# Used by the smoke-test job in .github/workflows/ci.yml.
APK=$1
PKG=io.github.gtesio.ditherforge
shot() {
  sleep "$2"
  adb exec-out screencap -p > shot.png
  echo "SCREENSHOT-BEGIN $1"; base64 -w0 shot.png; echo; echo "SCREENSHOT-END $1"
}
adb install -r "$APK" || exit 1
adb logcat -c
adb shell settings put system accelerometer_rotation 0
adb shell am start -W -n $PKG/.MainActivity
shot phone 25
# Phone rotated while running (the window must follow the new size).
adb shell settings put system user_rotation 1
shot phone-landscape 8
adb shell dumpsys window displays | grep -E "mCurrentRotation|cur=" | head -3
adb logcat -d | grep -E "DitherForge|ditherforge|RustPanic|winit|wgpu|eframe|egui|ActivityTaskManager|android_activity|NativeActivity|threaded_app" | tail -n 80
adb shell settings put system user_rotation 0
shot phone-back 6
adb shell am force-stop $PKG
adb shell wm size 1600x2560
adb shell wm density 320
adb shell am start -W -n $PKG/.MainActivity
shot tablet-upright 20
adb shell settings put system user_rotation 1
shot tablet-landscape 8
adb shell pidof $PKG && echo "SMOKE: running" || echo "SMOKE: not running"
adb logcat -d -s DitherForge:V AndroidRuntime:E libc:F DEBUG:F | tail -n 200
