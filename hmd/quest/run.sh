#!/usr/bin/env bash
# Builds yume-quest, installs it on the Quest that is plugged in, and opens it.
set -euo pipefail
cd "$(dirname "$0")"

adb=${ANDROID_HOME:-$HOME/Android/Sdk}/platform-tools/adb

./build.sh
"$adb" install -r target/yume-quest.apk
"$adb" shell am start -n io.github.yume02kki.yumequest/android.app.NativeActivity
