#!/usr/bin/env sh
# The Android launch smoke (docs/modules/13-android.md), run in CI on an emulator: installs the debug
# APK, checks the manifest asks for the microphone, starts the app, and passes when the first
# screen (Sign in with publik, drawn by the web view) is on screen and the app has not crashed.
#
# Usage: smoke.sh <apk>. Needs adb with one device attached.
set -eu

apk="$1"
package=org.parley.app
out="${RUNNER_TEMP:-/tmp}/android-smoke"
mkdir -p "$out"

adb wait-for-device
adb install -r "$apk"

echo "The manifest asks for the microphone and the network:"
adb shell dumpsys package "$package" > "$out/package.txt"
grep -q "android.permission.RECORD_AUDIO" "$out/package.txt"
grep -q "android.permission.INTERNET" "$out/package.txt"
echo "  yes"

adb logcat -c
adb shell monkey -p "$package" -c android.intent.category.LAUNCHER 1 > /dev/null

# The first screen, read through the accessibility tree the web view exposes.
seen=no
i=0
while [ "$i" -lt 30 ]; do
  i=$((i + 1))
  sleep 4
  if ! adb shell pidof "$package" > /dev/null; then
    echo "The app is not running." >&2
    break
  fi
  adb shell uiautomator dump /sdcard/ui.xml > /dev/null 2>&1 || continue
  adb shell cat /sdcard/ui.xml > "$out/ui.xml" 2>/dev/null || continue
  if grep -q "Sign in with publik" "$out/ui.xml"; then
    seen=yes
    break
  fi
done

adb logcat -d > "$out/logcat.txt"
if grep -A3 -E "FATAL EXCEPTION|panicked at" "$out/logcat.txt"; then
  echo "The app crashed; see the log above." >&2
  exit 1
fi
if [ "$seen" != yes ]; then
  echo "The first screen did not appear. The end of the log:" >&2
  grep -iE "tauri|parley|chromium|RustStdoutStderr" "$out/logcat.txt" | tail -n 80 >&2 || true
  exit 1
fi
echo "The first screen is up: Sign in with publik."

# The app's own plugin is loaded (its Kotlin class is found by name, so a missing class would
# have crashed above); the running process is checked once more after the screen.
adb shell pidof "$package" > /dev/null
echo "Android smoke: ok"
