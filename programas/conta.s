# Faz contas por muitos tiques do relógio, sem nunca chamar o kernel. Se uma
# interrupção estragar um registrador, a conferência no fim percebe.
# Sai com 0 se está tudo certo, ou com 1.

.globl inicio
inicio:
    mov $300000000, %ecx
    mov $2, %edx
    mov $3, %ebx
    mov $5, %ebp
    mov $7, %esi
    mov $11, %r8d
    mov $13, %r9d
    mov $17, %r10d
    mov $19, %r11d
    mov $23, %r12d
    mov $29, %r13d
    mov $31, %r14d
    mov $37, %r15d
    xor %eax, %eax
repetir:
    add $3, %rax
    dec %ecx
    jnz repetir

    mov $1, %edi
    cmp $900000000, %rax
    jne sair
    add %rdx, %rbx              # soma todos: 2+3+5+7+11+...+37 = 197
    add %rbp, %rbx
    add %rsi, %rbx
    add %r8, %rbx
    add %r9, %rbx
    add %r10, %rbx
    add %r11, %rbx
    add %r12, %rbx
    add %r13, %rbx
    add %r14, %rbx
    add %r15, %rbx
    cmp $197, %rbx
    jne sair
    xor %edi, %edi
sair:
    mov $0x2000001, %eax        # exit
    syscall
    ud2
