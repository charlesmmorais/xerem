# Faz uma chamada BSD que não existe. O XNU encerra o programa.

.globl inicio
inicio:
    mov $0x2001000, %eax        # bem além da última
    syscall

    mov $100, %edi              # só chega aqui se o kernel deixar passar
    jnc sair
    mov %eax, %edi
sair:
    mov $0x2000001, %eax        # exit
    syscall
    ud2
