#!/usr/bin/env bash
set -euo pipefail
app_dir=$(cd -- "$(dirname -- "$0")" && pwd)
repo_dir=$(cd -- "$app_dir/../.." && pwd)
output="$repo_dir/target/vision-portable"
bundle=org.lilyco.portablevision
case "${1:-}" in
    android)
        waydroid status | grep -q 'Session:[[:space:]]*RUNNING' || {
            printf 'Waydroid session must be running.\n' >&2
            exit 1
        }
        waydroid app install "$output/android/lilyco-vision-debug.apk"
        waydroid app launch "$bundle"
        ;;
    windows)
        wine "$output/windows/Lilyco-Vision.exe"
        ;;
    linux)
        "$output/linux/lilyco-vision"
        ;;
    harmony)
        if [[ $# -gt 2 ]]; then
            printf 'Pass at most one HAP path.\n' >&2
            exit 2
        fi
        package=${2:-"$output/harmony/project/entry/build/default/outputs/default/entry-default-unsigned.hap"}
        tools_dir=${VISION_HARMONY_TOOLS:-"$HOME/opt/harmonyos/command-line-tools"}
        hdc="$tools_dir/sdk/default/openharmony/toolchains/hdc"
        if ! install_result=$("$hdc" install "$package" 2>&1); then
            printf '%s\n' "$install_result" >&2
            exit 1
        fi
        printf '%s\n' "$install_result"
        grep -Eiq 'install (bundle |app |hap )?success(fully)?|success(fully)? installed' <<<"$install_result" || exit 1
        if ! launch_result=$("$hdc" shell aa start -b "$bundle" -m entry -a EntryAbility 2>&1); then
            printf '%s\n' "$launch_result" >&2
            exit 1
        fi
        printf '%s\n' "$launch_result"
        grep -Eiq 'start ability successfully' <<<"$launch_result"
        ;;
    mcu)
        emulator=${VISION_QEMU_ARM:-qemu-system-arm}
        command -v "$emulator" >/dev/null || {
            printf 'qemu-system-arm with the mps2-an386 machine is required.\n' >&2
            exit 1
        }
        firmware="$output/firmware/thumbv7em-none-eabi/release/lilyco-vision-mcu"
        test -f "$firmware"
        result=$(timeout 20s "$emulator" -M mps2-an386 -nographic -monitor none \
            -semihosting-config enable=on,target=native -kernel "$firmware" 2>&1)
        printf '%s\n' "$result"
        grep -qx 'LILYCO MCU PASS' <<<"$result"
        ;;
    *)
        printf 'usage: bash %s android|windows|linux|harmony [app.hap]|mcu\n' "$0" >&2
        exit 2
        ;;
esac
