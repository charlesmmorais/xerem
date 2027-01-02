# Tenta escrever no próprio código, que só pode ser lido e executado.

.globl inicio
inicio:
    movb $0, inicio(%rip)
    mov $0x2000001, %eax        # exit: só chega aqui se a escrita funcionar
    xor %edi, %edi
    syscall
    ud2
