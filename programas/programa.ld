/* Onde cada parte de um programa fica na memória.
 *
 * A primeira página fica vaga para o cabeçalho Mach-O, que macho.py escreve. */

ENTRY(inicio)

PHDRS
{
    codigo     PT_LOAD FLAGS(5);
    constantes PT_LOAD FLAGS(4);
    dados      PT_LOAD FLAGS(6);
}

SECTIONS
{
    . = 0x100001000;
    .text : { *(.text .text.*) } :codigo
    . = ALIGN(4096);
    .rodata : { *(.rodata .rodata.*) } :constantes
    . = ALIGN(4096);
    .data : { *(.data .data.*) *(.got .got.*) } :dados
    .bss : { *(.bss .bss.*) } :dados
    /DISCARD/ : { *(.eh_frame*) *(.note .note.*) *(.comment) }
}
