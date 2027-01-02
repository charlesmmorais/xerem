# Xerém

**Um XNU em grãos.** Kernel didático em Rust, para x86_64, que roda programas Mach-O simples sem recompilar.

Xerém é o milho quebrado em pedaços miúdos. Aqui, o que se quebra é o XNU, o kernel do macOS: cada grão é uma lição curta que termina em um kernel que funciona.

> **Estado:** grão 4 de 9. O kernel roda programas Mach-O estáticos que usam `write` e `exit`, e responde como o XNU nos 11 testes. Ainda não há `fork`, arquivos nem Mach IPC.

## Rodar

No Linux ou no WSL 2, com Debian ou Ubuntu:

```sh
sudo apt install build-essential git qemu-system-x86 xorriso ovmf
# e o Rust, se ainda não tiver: https://rustup.rs

./xerem.sh rodar     # para sair: Ctrl+A, depois X
./xerem.sh testar    # confere vários cenários e compara com o XNU
```

Saída esperada (a memória livre e o número de trocas variam um pouco):

```
Xerém 0.4.0 (grão 4)
Memória livre: 253 MiB
Escrever no código do kernel: recusado, a página não permite
Ler 0xffffffffd0000000: recusado, não há página ali
Ler 0xffffffffd0000000 depois de mapear: 0xca11ab1e
Duas threads em 30 tiques: 30 trocas, nenhuma pedida por elas
Tarefa 1: escreveu 1 em 0x400000 e leu 1
Tarefa 2: escreveu 2 em 0x400000 e leu 2
Tarefa 1: escreveu 1 em 0x400000 e leu 1
Tarefa 2: escreveu 2 em 0x400000 e leu 2
Threads e tarefas encerradas: nenhuma página perdida
...
--- ola
Olá de um Mach-O estático
--- ola: 7
...
O kernel continua de pé. CPU parada.
```

## Os grãos

| Grão | Assunto | Estado |
| --- | --- | --- |
| 1 | [Boot e porta serial](docs/grao-01-boot.md) | Pronto |
| 2 | [Memória física e virtual](docs/grao-02-memoria.md) | Pronto |
| 3 | [Tarefas, threads e escalonador](docs/grao-03-threads.md) | Pronto |
| 4 | [Mach-O estático, `write` e `exit`](docs/grao-04-macho.md) | Pronto |
| 5 | `fork`, `execve`, `wait4` e arquivos | A fazer |
| 6 | Portas, direitos e `mach_msg` | A fazer |
| 7 | Servidor bootstrap | A fazer |
| 8 | Drivers no papel do IOKit | A fazer |
| 9 | dyld e libSystem (extensão) | A fazer |

O código cresce a cada grão. No começo de cada lição há o commit com o código exatamente como ela o descreve.

## Como sabemos que é compatível

Os [programas de teste](programas/README.md) rodam primeiro no XNU de verdade, e a resposta dele vira o gabarito. Depois os mesmos arquivos rodam no Xerém, e o teste compara a saída e o código de cada um.

## Regras do projeto

- **Caber na cabeça.** O teto é de 10 mil linhas até o grão 8.
- **Uma versão de referência.** A compatibilidade é com o `xnu-12377.121.6` em x86_64, e só com ele.
- **Código próprio.** Nada é copiado ou traduzido do XNU. A origem de cada número está em [PROCEDENCIA.md](PROCEDENCIA.md).

## Licença

[MIT](LICENSE). O Limine, baixado na compilação, tem [licença própria](https://github.com/limine-bootloader/limine/blob/v9.6.7-binary/LICENSE).

Projeto independente, sem vínculo com a Apple. macOS é marca da Apple Inc.
