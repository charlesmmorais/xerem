# Menor programa útil para o XNU em x86_64: write e exit, sem biblioteca.
#
# O número da chamada vai em rax. O byte alto é a classe: 2 quer dizer BSD.
# Argumentos: rdi, rsi, rdx, r10, r8, r9.

.globl inicio
inicio:
    mov $0x2000004, %eax        # write
    mov $1, %edi                # saída padrão
    lea texto(%rip), %rsi
    mov $(fim - texto), %edx
    syscall

    mov $0x2000001, %eax        # exit
    mov $7, %edi                # um código incomum, fácil de reconhecer
    syscall
    ud2                         # exit não volta; se voltar, quebre aqui

texto:
    .ascii "Olá de um Mach-O estático\n"
fim:
