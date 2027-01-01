/* Onde cada parte do kernel fica na memória.
 *
 * O kernel mora nos últimos 2 GiB do espaço de endereços ("higher half").
 * A parte baixa fica livre para os programas de usuário, a partir do grão 4. */

ENTRY(kmain)

PHDRS
{
    /* Cada segmento tem só as permissões de que precisa: 4 = ler, 2 = escrever, 1 = executar. */
    codigo     PT_LOAD FLAGS(5);
    constantes PT_LOAD FLAGS(4);
    dados      PT_LOAD FLAGS(6);
}

SECTIONS
{
    . = 0xffffffff80000000;

    .text : { *(.text .text.*) } :codigo

    . = ALIGN(4096);
    .rodata : { *(.rodata .rodata.*) } :constantes

    . = ALIGN(4096);
    .data : {
        /* O Limine procura a marca de revisão aqui e escreve a resposta nela. */
        KEEP(*(.limine_requests))
        *(.data .data.*)
    } :dados
    .bss : { *(.bss .bss.*) *(COMMON) } :dados

    /DISCARD/ : { *(.eh_frame*) *(.note .note.*) *(.comment) }
}
