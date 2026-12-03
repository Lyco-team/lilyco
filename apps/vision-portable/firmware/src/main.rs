#![no_std]
#![no_main]

use core::arch::{asm, global_asm};
use core::panic::PanicInfo;
use lilyco_vision_core::{crop_rgba, Region};

global_asm!(
    ".section .vectors,\"a\",%progbits",
    ".word _stack_top",
    ".word Reset",
    ".rept 14",
    ".word Fault",
    ".endr",
);

#[no_mangle]
extern "C" fn Reset() -> ! {
    let mut source = [0; 16];
    for (index, value) in source.iter_mut().enumerate() {
        *value = index as u8 + 1;
    }
    let mut result = [0; 8];
    let passed = Region::parse("2,2,1,0", (2, 2))
        .and_then(|region| crop_rgba(&source, (2, 2), region, &mut result))
        .is_ok()
        && result == [5, 6, 7, 8, 13, 14, 15, 16];
    if passed {
        finish(b"LILYCO MCU PASS\n\0", 0)
    }
    finish(b"LILYCO MCU FAIL\n\0", 1)
}

#[no_mangle]
extern "C" fn Fault() -> ! {
    loop {
        core::hint::spin_loop();
    }
}

#[panic_handler]
fn panic(_: &PanicInfo<'_>) -> ! {
    finish(b"LILYCO MCU PANIC\n\0", 1)
}

fn finish(message: &'static [u8], code: u32) -> ! {
    let exit = [0x20026_u32, code];
    // The QEMU semihosting ABI reads the string and the exit block through r1.
    unsafe {
        asm!("bkpt 0xab", inout("r0") 4_u32 => _, inout("r1") message.as_ptr() => _, options(nostack));
        asm!("bkpt 0xab", inout("r0") 0x20_u32 => _, inout("r1") exit.as_ptr() => _, options(nostack));
    }
    Fault()
}
