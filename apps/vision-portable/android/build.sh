#!/usr/bin/env bash
set -euo pipefail
app_dir=$(cd -- "$(dirname -- "$0")/.." && pwd)
repo_dir=$(cd -- "$app_dir/../.." && pwd)
output="$repo_dir/target/vision-portable/android"
sdk_dir=${ANDROID_HOME:-${ANDROID_SDK_ROOT:-"$HOME/Android/Sdk"}}
tools_dir="$sdk_dir/build-tools/${VISION_ANDROID_BUILD_TOOLS:-36.0.0}"
platform="$sdk_dir/platforms/android-${VISION_ANDROID_API:-36}/android.jar"
mkdir -p "$output"/{assets,classes,dex}
python3 "$app_dir/build_web.py"
cp "$output/../index.html" "$output/assets/index.html"
javac --release 8 -cp "$platform" -d "$output/classes" "$app_dir/android/VisionActivity.java"
mapfile -t classes < <(find "$output/classes/org/lilyco/portablevision" -name '*.class' -print)
"$tools_dir/d8" --lib "$platform" --min-api 26 --output "$output/dex" "${classes[@]}"
"$tools_dir/aapt2" link -I "$platform" -A "$output/assets" \
    --manifest "$app_dir/android/AndroidManifest.xml" \
    --min-sdk-version 26 --target-sdk-version 36 --version-code 1 --version-name 0.1.0 \
    -o "$output/base.apk"
cp "$output/dex/classes.dex" "$output/classes.dex"
(cd "$output" && zip -q -0 base.apk classes.dex)
"$tools_dir/zipalign" -f -P 16 4 "$output/base.apk" "$output/aligned.apk"
if [[ ! -f "$output/debug.keystore" ]]; then
    keytool -genkeypair -keystore "$output/debug.keystore" -storepass android -keypass android \
        -alias androiddebugkey -dname "CN=Android Debug" -keyalg RSA -validity 3650
fi
"$tools_dir/apksigner" sign --ks "$output/debug.keystore" --ks-pass pass:android \
    --key-pass pass:android --out "$output/lilyco-vision-debug.apk" "$output/aligned.apk"
"$tools_dir/apksigner" verify "$output/lilyco-vision-debug.apk"
printf '%s\n' "$output/lilyco-vision-debug.apk"
