def main [] {
    let app = $env.FILE_PWD
    let output = ($app | path join '..' '..' 'target' 'vision-portable' | path expand)

    ^node ($app | path join 'tests' 'wasm.mjs') ($output | path join 'index.html')
    if $env.LAST_EXIT_CODE != 0 {
        exit $env.LAST_EXIT_CODE
    }

    [
        [platform artifact];
        [Linux 'lilyco-vision-linux-x86_64.tar.gz']
        [Windows 'lilyco-vision-windows-x86_64.zip']
        [Android 'android/lilyco-vision-debug.apk']
        [HarmonyOS 'harmony/project/entry/build/default/outputs/default/entry-default-unsigned.hap']
        [MCU 'firmware/thumbv7em-none-eabi/release/lilyco-vision-mcu']
    ] | each {|item|
        let path = ($output | path join $item.artifact)
        {platform: $item.platform, present: ($path | path exists), path: $path}
    }
}
