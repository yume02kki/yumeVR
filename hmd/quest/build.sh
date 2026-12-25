#!/usr/bin/env bash
# Builds target/yume-quest.apk.
set -euo pipefail
cd "$(dirname "$0")"

sdk=${ANDROID_HOME:-$HOME/Android/Sdk}
tools=$sdk/build-tools/36.0.0
android_jar=$sdk/platforms/android-34/android.jar
ndk=$sdk/ndk/27.3.13750724
compilers=$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin

loader_url=https://repo1.maven.org/maven2/org/khronos/openxr/openxr_loader_for_android/1.1.65/openxr_loader_for_android-1.1.65.aar
loader_sha256=a298c326085b09181c85235fb04d37510939bd30938ed4322c093c09780e8643
loader=target/openxr_loader.aar

debug_key=$HOME/.android/debug.keystore
apk=target/yume-quest.apk

# 1. Compile the Rust code for the Quest. The 32 is minSdkVersion from AndroidManifest.xml.
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$compilers/aarch64-linux-android32-clang
# The sound codec, Opus, is C code that is compiled along. These say which C compiler to use.
export CC_aarch64_linux_android=$compilers/aarch64-linux-android32-clang
export AR_aarch64_linux_android=$compilers/llvm-ar
export ANDROID_NDK_ROOT=$ndk
export CMAKE_POLICY_VERSION_MINIMUM=3.5
cargo build --release

# 2. Get the OpenXR loader, the library that finds the Quest's OpenXR runtime.
if ! echo "$loader_sha256 $loader" | sha256sum --check --status 2>/dev/null; then
    curl --fail --location --output "$loader" "$loader_url"
    echo "$loader_sha256 $loader" | sha256sum --check
fi

# 3. Pack the manifest and both libraries into an APK.
rm -rf target/apk
mkdir -p target/apk/lib/arm64-v8a
cp target/aarch64-linux-android/release/libyume_quest.so target/apk/lib/arm64-v8a/
unzip -q -j "$loader" jni/arm64-v8a/libopenxr_loader.so -d target/apk/lib/arm64-v8a
"$tools/aapt2" link --manifest AndroidManifest.xml -I "$android_jar" -o target/apk/unaligned.apk
(cd target/apk && zip -q -r unaligned.apk lib)
"$tools/zipalign" -f 4 target/apk/unaligned.apk "$apk"

# 4. Sign it. Android only installs signed apps, and this is the usual key for test builds.
if [ ! -f "$debug_key" ]; then
    mkdir -p "$(dirname "$debug_key")"
    keytool -genkeypair -keystore "$debug_key" -alias androiddebugkey \
        -storepass android -keypass android -dname "CN=Android Debug" \
        -keyalg RSA -keysize 2048 -validity 10000
fi
"$tools/apksigner" sign --ks "$debug_key" --ks-pass pass:android "$apk"

echo "Built hmd/quest/$apk"
