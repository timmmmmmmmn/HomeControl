#!/bin/sh
# Bouwt de Rust-kern voor Android en daarna de APK (app/build/outputs/apk/release/app-release.apk).
set -e
cd "$(dirname "$0")"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$HOME/Library/Android/sdk/ndk/30.0.16248370}"
export JAVA_HOME="${JAVA_HOME:-/Applications/Android Studio.app/Contents/jbr/Contents/Home}"
SDK="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
# Slint bouwt een stukje Java mee en moet android.jar en d8 kunnen vinden
export ANDROID_JAR="${ANDROID_JAR:-$(ls -d "$SDK"/platforms/android-*/android.jar | sort -V | tail -1)}"
BT="$(ls -d "$SDK"/build-tools/*/ | sort -V | tail -1)"
export ANDROID_BUILD_TOOLS_VERSION="$(basename "$BT")"
export ANDROID_D8_JAR="${BT}lib/d8.jar"
export PATH="$JAVA_HOME/bin:$PATH"
(cd .. && cargo ndk -t arm64-v8a --platform 28 --link-libcxx-shared -o android/app/src/main/jniLibs build --release --lib)
./gradlew assembleRelease --console=plain -q
ls -la app/build/outputs/apk/release/*.apk
