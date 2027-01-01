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

    /* As marcas codigo_*, constantes_* e dados_* dizem ao kernel onde ele mesmo
     * está, para ele remapear cada parte com a permissão certa. */
    codigo_inicio = .;
    .text : { *(.text .text.*) } :codigo
    . = ALIGN(4096);
    codigo_fim = .;

    constantes_inicio = .;
    .rodata : {
        /* Pares (instrução que pode falhar, onde continuar); ver excecoes.rs. */
        . = ALIGN(8);
        recuperacao_inicio = .;
        KEEP(*(.rodata.recuperacao))
        recuperacao_fim = .;
        *(.rodata .rodata.*)
    } :constantes
    . = ALIGN(4096);
    constantes_fim = .;

    dados_inicio = .;
    .data : {
        /* O Limine procura os pedidos aqui e escreve as respostas neles. */
        KEEP(*(.limine_requests))
        *(.data .data.*)
        *(.got .got.*) /* endereços que o compilador prefere buscar na memória */
    } :dados
    .bss : { *(.bss .bss.*) *(COMMON) } :dados
    . = ALIGN(4096);
    dados_fim = .;

    /* Nomes das funções, para depurar. Ficam no arquivo e não vão para a memória. */
    .symtab : { *(.symtab) }
    .shstrtab : { *(.shstrtab) }
    .strtab : { *(.strtab) }

    /DISCARD/ : { *(.eh_frame*) *(.note .note.*) *(.comment) }
}
