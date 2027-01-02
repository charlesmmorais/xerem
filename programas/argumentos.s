# Confere a pilha que o kernel prepara: quantidade de argumentos no topo e,
# logo acima, o endereço de cada um. Escreve o argumento 0, que é o caminho do
# programa, e sai com a quantidade (1). Uma pilha desalinhada soma 16 ou mais.
#
# O XNU só garante um múltiplo de 8, o tamanho de um endereço. Os 16 que as
# funções em C esperam ficam por conta do código que roda antes de `main`.

.globl inicio
inicio:
    mov %rsp, %rbx
    mov 8(%rsp), %rsi           # argv[0]
    xor %edx, %edx
contar:                         # o texto termina em zero
    cmpb $0, (%rsi,%rdx)
    je escrever
    inc %rdx
    jmp contar
escrever:
    mov $0x2000004, %eax        # write
    mov $1, %edi
    syscall

    mov (%rbx), %rdi            # argc
    and $7, %ebx
    shl $4, %ebx
    add %ebx, %edi
    mov $0x2000001, %eax        # exit
    syscall
    ud2
