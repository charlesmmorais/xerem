# O mesmo que desconhecida.s, na classe Mach: o número 0 não é de ninguém.

.globl inicio
inicio:
    mov $0x1000000, %eax
    syscall

    mov $100, %edi              # só chega aqui se o kernel deixar passar
    mov $0x2000001, %eax        # exit
    syscall
    ud2
