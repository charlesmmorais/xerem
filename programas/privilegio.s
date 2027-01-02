# Tenta parar a CPU, o que só o kernel pode fazer.

.globl inicio
inicio:
    hlt
    mov $0x2000001, %eax        # exit: só chega aqui se a instrução funcionar
    xor %edi, %edi
    syscall
    ud2
