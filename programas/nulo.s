# Lê o endereço zero. O kernel deve encerrar o programa e seguir em frente.

.globl inicio
inicio:
    xor %eax, %eax
    mov (%rax), %rdi
    mov $0x2000001, %eax        # exit: só chega aqui se a leitura funcionar
    syscall
    ud2
