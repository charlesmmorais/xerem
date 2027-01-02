# Tenta ler a memória do kernel, no topo do espaço de endereços.

.globl inicio
inicio:
    mov $0xffffffff80000000, %rax
    mov (%rax), %rdi
    mov $0x2000001, %eax        # exit: só chega aqui se a leitura funcionar
    syscall
    ud2
