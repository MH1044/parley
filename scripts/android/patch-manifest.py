#!/usr/bin/env python3
"""Adds what the Android build needs to the manifest `cargo tauri android init` generates
(docs/modules/13-android.md): the INTERNET and RECORD_AUDIO permissions, a microphone that is not
required (a phone without one can still learn), and no cloud backup of the app's private storage,
which holds the publik credential and the learner's own key.

Usage: patch-manifest.py <AndroidManifest.xml>. Running it twice changes nothing more."""

import sys

PERMISSIONS = [
    '<uses-permission android:name="android.permission.INTERNET" />',
    '<uses-permission android:name="android.permission.RECORD_AUDIO" />',
    '<uses-feature android:name="android.hardware.microphone" android:required="false" />',
]


def main(path: str) -> None:
    with open(path, encoding="utf-8") as f:
        text = f.read()
    missing = [line for line in PERMISSIONS if line.split('"')[1] not in text]
    if missing:
        marker = "<application"
        at = text.index(marker)
        text = text[:at] + "\n    ".join(missing) + "\n\n    " + text[at:]
    if 'android:allowBackup="false"' not in text:
        if "android:allowBackup=" in text:
            text = text.replace('android:allowBackup="true"', 'android:allowBackup="false"')
        else:
            text = text.replace("<application", '<application android:allowBackup="false"', 1)
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)


if __name__ == "__main__":
    main(sys.argv[1])
