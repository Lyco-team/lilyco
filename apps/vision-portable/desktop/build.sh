#!/usr/bin/env bash
set -euo pipefail
app_dir=$(cd -- "$(dirname -- "$0")/.." && pwd)
repo_dir=$(cd -- "$app_dir/../.." && pwd)
output="$repo_dir/target/vision-portable"
python3 "$app_dir/build_web.py"
case "${1:-}" in
    linux)
        mkdir -p "$output/linux"
        cc -Wall -Wextra -Werror -O2 "$app_dir/desktop/launch.c" -o "$output/linux/lilyco-vision"
        cp "$output/index.html" "$output/linux/index.html"
        tar -czf "$output/lilyco-vision-linux-x86_64.tar.gz" -C "$output/linux" lilyco-vision index.html
        ;;
    windows)
        mkdir -p "$output/windows"
        zig cc -target x86_64-windows-gnu -Wall -Wextra -Werror -O2 -Wl,--subsystem,windows \
            "$app_dir/desktop/launch.c" -lshell32 -luser32 -o "$output/windows/Lilyco-Vision.exe"
        cp "$output/index.html" "$output/windows/index.html"
        (cd "$output/windows" && zip -q "$output/lilyco-vision-windows-x86_64.zip" Lilyco-Vision.exe index.html)
        ;;
    *)
        printf 'usage: bash %s linux|windows\n' "$0" >&2
        exit 2
        ;;
esac
