#!/usr/bin/env bash
set -euo pipefail
app_dir=$(cd -- "$(dirname -- "$0")" && pwd)
repo_dir=$(cd -- "$app_dir/../.." && pwd)
output="$repo_dir/target/vision-portable"
release="$output/release"
mkdir -p "$release"
cp "$output/lilyco-vision-linux-x86_64.tar.gz" "$output/lilyco-vision-windows-x86_64.zip" "$release/"
cp "$output/android/lilyco-vision-debug.apk" "$release/lilyco-vision-android-debug.apk"
cp "$output/index.html" "$release/lilyco-vision-web.html"
cp "$output/firmware/thumbv7em-none-eabi/release/lilyco-vision-mcu" "$release/lilyco-vision-cortex-m4.elf"
cp "$repo_dir/LICENSE" "$release/LICENSE.txt"
hap="$output/harmony/project/entry/build/default/outputs/default/entry-default-unsigned.hap"
if [[ -f "$hap" ]]; then
    cp "$hap" "$release/lilyco-vision-harmony-unsigned.hap"
fi
python3 "$app_dir/tests/packages.py" "$release"
cd "$release"
sha256sum LICENSE.txt lilyco-vision-* > SHA256SUMS.txt
sha256sum --check SHA256SUMS.txt
