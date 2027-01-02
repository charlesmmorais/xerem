# Procedência

De onde vem cada número ou formato que o kernel não inventou. Anotamos valores e regras, nunca código. Todo grão novo acrescenta suas linhas aqui.

| Item | Onde é usado | Origem |
| --- | --- | --- |
| Marca de revisão do protocolo e estado da CPU no início | `limine.rs`, `main.rs` | [Protocolo de boot do Limine](https://github.com/limine-bootloader/limine-protocol/blob/509d88368e72cd76b6e334a293640d51dc34e253/PROTOCOL.md) |
| Pedidos ao Limine: janela física, mapa de memória e endereço do kernel | `limine.rs` | O mesmo documento |
| Formato das tabelas de páginas, GDT, TSS, IDT, CR0, CR2, CR3 e EFER | `memoria/tabelas.rs`, `segmentos.rs`, `excecoes.rs`, `cpu.rs` | Manual da Intel, volume 3, e manual da AMD, volume 2 |
| Ideia da tabela de recuperação de faltas | `excecoes.rs`, `linker.ld` | Técnica comum em kernels; o XNU a usa em `osfmk/i386/trap.c` |
| Registradores do APIC local e seu temporizador | `relogio.rs` | Manual da Intel, volume 3, capítulo do APIC |
| Frequência e portas do PIT | `relogio.rs` | Documentação pública do chip 8254 e convenção do PC |
| Escala de prioridades (0 a 127, normal 31) | `threads.rs` | `osfmk/kern/sched.h`, do XNU |
| Registradores do 16550 e endereço da COM1 | `serial.rs` | Documentação pública do chip 16550 e convenção do PC |
| Porta `0xf4` e código de saída | `cpu.rs`, `xerem.sh` | Dispositivo `isa-debug-exit` do QEMU |
| Formato Mach-O: cabeçalho, `LC_SEGMENT_64` e `LC_UNIXTHREAD` | `macho.rs`, `programas/macho.py` | Definições públicas em `EXTERNAL_HEADERS/mach-o/loader.h` e `osfmk/mach/i386/thread_status.h`, do XNU |
| Números e convenção das syscalls BSD | `chamadas.rs`, `programas/*.s` | `bsd/kern/syscalls.master` e `osfmk/mach/i386/syscall_sw.h`, do XNU |
| Formato da pilha inicial e endereço dela | `processos.rs` | Comentário em `bsd/kern/kern_exec.c` e constante em `osfmk/mach/i386/vm_param.h`, do XNU |
| Seletores de usuário e limite dos endereços | `segmentos.rs`, `memoria/mod.rs` | `osfmk/i386/seg.h` e `osfmk/mach/i386/vm_param.h`, do XNU |
| Sinal para cada exceção | `excecoes.rs` | Medido no PureDarwin nos casos testados; os demais, de `osfmk/i386/trap.c` e `bsd/uxkern/ux_exception.c` |
| Instrução `syscall` e seus registradores | `cpu.rs`, `excecoes.rs` | Manual da AMD, volume 2 |
| Números de erro | `arquivos.rs` | `bsd/sys/errno.h`, do XNU |
| Respostas de `fork`, status de `wait4` e opções | `processos.rs`, `programas/src/lib.rs` | `osfmk/i386/bsd_i386.c` e `bsd/sys/wait.h`, do XNU, conferidos no PureDarwin |
| Ordem do `wait4`: primeiro o status, depois recolher o filho | `chamadas.rs` | Observada em `bsd/kern/kern_exit.c` e medida no PureDarwin |
| Números das chamadas Mach e ordem dos argumentos | `mach.rs`, `programas/src/mach.rs` | `osfmk/kern/syscall_sw.c` e `osfmk/mach/mach_traps.h`, do XNU |
| Formato das mensagens, modos, opções e códigos de erro | `mensagens.rs`, `nomes.rs` | `osfmk/mach/message.h`, `osfmk/mach/port.h` e `osfmk/mach/kern_return.h`, do XNU, conferidos no PureDarwin |
| Limite de 5 mensagens por fila e aviso de número 71 | `portas.rs`, `mensagens.rs` | `osfmk/mach/port.h` e `osfmk/mach/notify.h`, do XNU, e medidos no PureDarwin |
| Mensagens 3409 e 3410, para ler e trocar a porta de bootstrap | `mach.rs`, `programas/src/mach.rs` | Contadas em `osfmk/mach/task.defs`, do XNU, e confirmadas no PureDarwin |
| O que acontece com os direitos quando uma mensagem falha | `mensagens.rs` | Medido no PureDarwin e entendido em `osfmk/ipc/ipc_kmsg.c` |
| Conjuntos de portas: chamadas, erros e a ordem em que as portas são atendidas | `mach.rs`, `nomes.rs`, `portas.rs` | `osfmk/kern/syscall_sw.c` e `osfmk/mach/kern_return.h`, do XNU; a ordem foi medida no PureDarwin |
| Devolução de uma porta: chamada 77 e mensagem 69 | `mach.rs`, `mensagens.rs` | `osfmk/mach/mach_traps.h` e `osfmk/mach/notify.h`, do XNU, e medidos no PureDarwin |
| Regra dos círculos de portas | `portas.rs` | Comentários de `osfmk/ipc/ipc_port.c`, do XNU, e medida no PureDarwin |
| Resultados esperados | `programas/esperado.txt` | Medidos no PureDarwin 2026.12 (`xnu-12377.121.6`, x86_64) |
