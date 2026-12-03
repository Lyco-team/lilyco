#!/usr/bin/env bash
set -euo pipefail
app_dir=$(cd -- "$(dirname -- "$0")/.." && pwd)
repo_dir=$(cd -- "$app_dir/../.." && pwd)
output="$repo_dir/target/vision-portable/harmony"
tools_dir=${VISION_HARMONY_TOOLS:-"$HOME/opt/harmonyos/command-line-tools"}
project="$output/project"
python3 "$app_dir/build_web.py"
mkdir -p "$project/entry/src/main/resources/rawfile" "$project/node_modules/@ohos"
cp -R "$app_dir/harmony/project/." "$project/"
cp "$output/../index.html" "$project/entry/src/main/resources/rawfile/index.html"
python3 "$app_dir/harmony/icon.py" "$project/AppScope/resources/base/media/app_icon.png"
ln -sfn "$tools_dir/hvigor/hvigor" "$project/node_modules/@ohos/hvigor"
ln -sfn "$tools_dir/hvigor/hvigor-ohos-plugin" "$project/node_modules/@ohos/hvigor-ohos-plugin"
cd "$project"
"$tools_dir/bin/hvigorw" --mode module -p module=entry@default -p product=default \
    -p buildMode=debug assembleHap --no-daemon
find "$project/entry/build" -name '*.hap' -print
