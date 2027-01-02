# Pede ao kernel que escreva a memória dele próprio na saída. O programa não
# pode ler aquilo, mas o kernel pode: se ele não conferir o endereço, entrega.
# Sai com o errno (14, EFAULT), ou com 100 se o kernel obedeceu.

.globl inicio
inicio:
    mov $0x2000004, %eax        # write
    mov $1, %edi
    mov $0xffffffff80000000, %rsi
    mov $16, %edx
    syscall

    mov $100, %edi
    jnc sair
    mov %eax, %edi
sair:
    mov $0x2000001, %eax        # exit
    syscall
    ud2
