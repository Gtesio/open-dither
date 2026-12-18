#!/bin/sh
# Installs the APK on the running emulator, starts it, and reports whether it is still
# alive after a while, with its log and a screenshot (base64 between markers, so it
# can be read from the job log). Used by the smoke-test job in .github/workflows/ci.yml.
set -x
APK=$1
adb install -r "$APK" || exit 1
adb logcat -c
adb shell am start -W -n io.github.gtesio.ditherforge/.MainActivity
sleep 30
adb shell pidof io.github.gtesio.ditherforge && echo "SMOKE: running" || echo "SMOKE: not running"
adb logcat -d -s DitherForge:V AndroidRuntime:E libc:F DEBUG:F | tail -n 200
adb exec-out screencap -p > shot.png
echo "SCREENSHOT-BEGIN"; base64 -w0 shot.png; echo; echo "SCREENSHOT-END"
