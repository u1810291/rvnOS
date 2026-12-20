/*
 * Linked at address 0 as a PIE; entry.s relocates the image to wherever the bootloader put
 * it. Layout: header + code, read-only data and relocations, data, then NOLOAD BSS and boot
 * stack (covered by the Image header's image_size, not present in the file).
 */
ENTRY(_start)

SECTIONS
{
    . = 0;
    __image_start = .;

    .text : {
        KEEP(*(.text.head))
        *(.text .text.*)
    }

    . = ALIGN(4096);
    __rodata_start = .;   /* text: RX below, read-only data: R from here */
    .rodata : { *(.rodata .rodata.*) }
    .data.rel.ro : { *(.data.rel.ro .data.rel.ro.*) }
    .dynsym : { *(.dynsym) }
    .dynstr : { *(.dynstr) }
    .gnu.hash : { *(.gnu.hash) }
    .hash : { *(.hash) }
    .rela.dyn : ALIGN(8) {
        __rela_start = .;
        *(.rela .rela.*)
        __rela_end = .;
    }

    . = ALIGN(4096);
    __data_start = .;     /* RW, never executable, from here to __image_end */
    .data : { *(.data .data.*) }
    .got : { *(.got .got.*) }
    .dynamic : { *(.dynamic) }

    .bss (NOLOAD) : ALIGN(16) {
        __bss_start = .;
        *(.bss .bss.*)
        *(COMMON)
        . = ALIGN(16);
        __bss_end = .;
    }

    /* Not zeroed at boot: nothing reads stack memory before writing it. */
    .stack (NOLOAD) : ALIGN(16) {
        __boot_stack_bottom = .;
        . += 0x10000;
        __boot_stack_top = .;
    }

    . = ALIGN(4096);
    __image_end = .;
    __image_size = __image_end - __image_start;

    /DISCARD/ : {
        *(.eh_frame .eh_frame_hdr .eh_frame.*)
        *(.note .note.*)
        *(.comment)
        *(.interp)
    }
}
