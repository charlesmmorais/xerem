# Passa ao kernel um endereço que não existe. Ele precisa recusar, e não cair.
# Sai com o errno (14, EFAULT), ou com 100 se o kernel aceitou.

.globl inicio
inicio:
    mov $0x2000004, %eax        # write
    mov $1, %edi
    mov $0x10, %esi             # dentro da página zero
    mov $5, %edx
    syscall

    mov $100, %edi
    jnc sair
    mov %eax, %edi
sair:
    mov $0x2000001, %eax        # exit
    syscall
    ud2
