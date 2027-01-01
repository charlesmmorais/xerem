# Confere como o kernel avisa um erro: a flag de carry ligada e o errno em rax.
# Sai com o errno (9, EBADF), ou com 100 se o carry não veio ligado.

.globl inicio
inicio:
    mov $0x2000004, %eax        # write
    mov $99, %edi               # descritor que não existe
    lea inicio(%rip), %rsi
    mov $1, %edx
    syscall

    mov $100, %edi
    jnc sair
    mov %eax, %edi
sair:
    mov $0x2000001, %eax        # exit
    syscall
    ud2
