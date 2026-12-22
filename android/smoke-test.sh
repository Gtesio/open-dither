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
FAILED=0
# The app must own the screen: a system dialog over it would swallow every tap.
focused() {
  if adb shell dumpsys activity activities | grep -i topResumedActivity | grep -q "$PKG/"; then
    echo "SMOKE: $1 in front"
  else
    echo "SMOKE: $1 NOT in front"; FAILED=1
  fi
}
# Why the app stopped, if it did: crash or "not responding", with our thread's stack.
why() {
  adb logcat -d -b all | grep -E "ANR in|Input dispatching|FATAL|Fatal signal|Reason:|panic|Force finishing" | tail -n 20
  adb logcat -d -b main,crash,system | grep -iE "ditherforge|DitherForge|wgpu|vulkan" | tail -n 150
  adb logcat -d -b events | grep "$PKG" | tail -n 40
  adb root; adb wait-for-device; sleep 2
  adb shell "cat /data/anr/anr_* 2>/dev/null" | grep -A3000 "Cmd line: $PKG" | head -n 700
}
# The emulator's launcher often stops responding while it boots: keep its dialog away.
adb shell settings put global hide_error_dialogs 1
adb shell am broadcast -a android.intent.action.CLOSE_SYSTEM_DIALOGS
adb shell am force-stop com.google.android.apps.nexuslauncher
adb install -r "$APK" || exit 1
sleep 20 # let the system settle after boot
adb logcat -c
adb shell settings put system accelerometer_rotation 0
adb shell am start -W -n $PKG/.MainActivity
shot phone 25
focused phone
# Phone tools on a blank canvas (positions for the 1080x2400 pixel_6): the panels, the
# keyboard under a number field, then Back until the app leaves the screen, still alive.
tap() { adb shell input tap "$1" "$2"; }
tap 540 1470
shot phone-canvas 4
focused phone-canvas
tap 270 2250
shot phone-dither 4
focused phone-dither
tap 630 2250
sleep 2
tap 1000 1543
shot phone-keyboard 4
focused phone-keyboard
# A field that the keyboard covers: it must stay open, with the field scrolled into view.
adb shell input keyevent 4
sleep 2
tap 960 2095
sleep 3
for i in 1 2 3 4 5 6 7 8; do
  adb shell dumpsys input_method | grep -q "mInputShown=true" || { echo "SMOKE: keyboard closed by itself"; FAILED=1; }
done
adb shell dumpsys input_method | grep -i "inputshown" | head -5
shot phone-low-field 1
for i in 1 2 3 4 5; do adb shell input keyevent 4; sleep 1; done
shot phone-after-back 2
adb shell pidof $PKG && echo "SMOKE: alive after Back" || { echo "SMOKE: gone after Back"; FAILED=1; }
adb shell am start -W -n $PKG/.MainActivity
shot phone-returned 5
focused phone-returned
# The work must survive the system ending the app.
adb shell am force-stop $PKG
adb shell am start -W -n $PKG/.MainActivity
shot phone-restored 10
focused phone-restored
# The device configuration changes while the app starts: it must not close by itself.
for i in 1 2 3 4 5 6; do
  adb shell "am force-stop $PKG; am start -n $PKG/.MainActivity; for s in 1.1 1.0 1.1 1.0 1.1 1.0; do sleep 0.1; settings put system font_scale \$s; done"
  sleep 6
  focused "changed at start $i"
done
adb logcat -d -s DitherForge:V | grep "before the window" | tail -n 5
# Phone rotated while running (the window must follow the new size).
adb shell settings put system accelerometer_rotation 1
adb emu rotate
shot phone-landscape 8
focused phone-landscape
adb shell dumpsys window displays | grep -E "mCurrentRotation" | head -2
adb logcat -d | grep -E "DitherForge|AndroidRuntime|ActivityTaskManager.*dither" | tail -n 30
adb emu rotate
adb emu rotate
adb emu rotate
shot phone-back 6
focused phone-back
adb shell am force-stop $PKG
adb shell wm size 1600x2560
adb shell wm density 320
sleep 10
adb shell am start -W -n $PKG/.MainActivity
shot tablet-upright 20
focused tablet-upright
adb emu rotate
shot tablet-landscape 8
focused tablet-landscape
# A change no manifest can declare makes Android recreate the activity: the app must come back.
# Several times, as it depends on timing.
OVERLAY=com.android.internal.display.cutout.emulation.tall
for i in 1 2 3; do
  adb shell cmd overlay enable $OVERLAY; sleep 8; focused "recreated $i.1"
  adb shell cmd overlay disable $OVERLAY; sleep 8; focused "recreated $i.2"
done
shot recreated 5
adb logcat -d -s DitherForge:V | grep -c "recreated: restarting"
adb shell pidof $PKG && echo "SMOKE: running" || { echo "SMOKE: not running"; FAILED=1; }
adb logcat -d -s DitherForge:V AndroidRuntime:E libc:F DEBUG:F | tail -n 200
[ $FAILED = 0 ] || why
exit $FAILED
