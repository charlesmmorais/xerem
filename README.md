# Xerém

**Um XNU em grãos.** Kernel didático em Rust, para x86_64, que roda programas Mach-O simples sem recompilar.

Xerém é o milho quebrado em pedaços miúdos. Aqui, o que se quebra é o XNU, o kernel do macOS: cada grão é uma lição curta que termina em um kernel que funciona.

> **Estado:** grão 7 de 9. Há um shell, tarefas que conversam por portas Mach e serviços achados pelo nome. Os 33 programas de teste dão a mesma resposta que no XNU, mas cobrem só uma pequena parte dele. Ainda não há disco, escrita em arquivos nem ponto flutuante.

## Rodar

No Linux ou no WSL 2, com Debian ou Ubuntu:

```sh
sudo apt install build-essential git qemu-system-x86 xorriso ovmf
# e o Rust, se ainda não tiver: https://rustup.rs

./xerem.sh rodar     # para sair: Ctrl+A, depois X
./xerem.sh testar    # confere vários cenários e compara com o XNU
```

O `rodar` faz as demonstrações de cada grão e abre um shell:

```
xerem$ ola
Olá de um Mach-O estático
[saiu com 7]
xerem$ echo um dois | cat
um dois
xerem$ nulo
[encerrado pelo sinal 11]
xerem$ exit
```

## Os grãos

| Grão | Assunto | Estado |
| --- | --- | --- |
| 1 | [Boot e porta serial](docs/grao-01-boot.md) | Pronto |
| 2 | [Memória física e virtual](docs/grao-02-memoria.md) | Pronto |
| 3 | [Tarefas, threads e escalonador](docs/grao-03-threads.md) | Pronto |
| 4 | [Mach-O estático, `write` e `exit`](docs/grao-04-macho.md) | Pronto |
| 5 | [`fork`, `execve`, `wait4`, arquivos e um shell](docs/grao-05-processos.md) | Pronto |
| 6 | [Portas, direitos e `mach_msg`](docs/grao-06-portas.md) | Pronto |
| 7 | [Serviços achados pelo nome](docs/grao-07-servicos.md) | Pronto |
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
