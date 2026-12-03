ENTRY(Reset)

MEMORY {
    ROM : ORIGIN = 0x00000000, LENGTH = 4M
    RAM : ORIGIN = 0x20000000, LENGTH = 4M
}

SECTIONS {
    .vectors ORIGIN(ROM) : ALIGN(256) {
        KEEP(*(.vectors))
    } > ROM

    .text : ALIGN(4) {
        *(.text .text.*)
        *(.rodata .rodata.*)
    } > ROM

    .ARM.exidx : {
        *(.ARM.exidx .ARM.exidx.*)
    } > ROM

    .data : ALIGN(4) {
        *(.data .data.*)
    } > RAM

    .bss (NOLOAD) : ALIGN(4) {
        *(.bss .bss.*)
        *(COMMON)
    } > RAM
}

_stack_top = ORIGIN(RAM) + LENGTH(RAM);
