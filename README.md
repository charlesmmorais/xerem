# Xerém

**Um XNU em grãos.** Kernel didático em Rust, para x86_64, que pretende rodar programas Mach-O simples sem recompilar.

Xerém é o milho quebrado em pedaços miúdos. Aqui, o que se quebra é o XNU, o kernel do macOS: cada grão é uma lição curta que termina em um kernel que funciona.

> **Estado:** grão 2 de 9. O kernel liga, assume a memória e sobrevive a um acesso inválido. Ele ainda não roda nenhum programa.

## Rodar

No Linux ou no WSL 2, com Debian ou Ubuntu:

```sh
sudo apt install build-essential git qemu-system-x86 xorriso ovmf
# e o Rust, se ainda não tiver: https://rustup.rs

./xerem.sh rodar     # para sair: Ctrl+A, depois X
./xerem.sh testar    # confere BIOS, UEFI, muita RAM e pilha estourada
```

Saída esperada:

```
Xerém 0.2.0 (grão 2)
Memória livre: 254 MiB
Escrever no código do kernel: recusado, a página não permite
Ler 0xffffffffd0000000: recusado, não há página ali
Ler 0xffffffffd0000000 depois de mapear: 0xca11ab1e
Páginas gastas em tabelas: 2
O kernel continua de pé. CPU parada.
```

## Os grãos

| Grão | Assunto | Estado |
| --- | --- | --- |
| 1 | [Boot e porta serial](docs/grao-01-boot.md) | Pronto |
| 2 | [Memória física e virtual](docs/grao-02-memoria.md) | Pronto |
| 3 | Tarefas, threads e escalonador | A fazer |
| 4 | Mach-O estático, `write` e `exit` | A fazer |
| 5 | `fork`, `execve`, `wait4` e arquivos | A fazer |
| 6 | Portas, direitos e `mach_msg` | A fazer |
| 7 | Servidor bootstrap | A fazer |
| 8 | Drivers no papel do IOKit | A fazer |
| 9 | dyld e libSystem (extensão) | A fazer |

Cada grão pronto tem uma tag. Para ver o código do tamanho que a lição descreve, use `git checkout grao-01`, `git checkout grao-02` e assim por diante.

## Como sabemos que é compatível

Os [programas de teste](programas/README.md) rodam primeiro no XNU de verdade, e a resposta dele vira o gabarito. Dois já passaram por lá e esperam o grão 4, quando o Xerém vai carregá-los.

## Regras do projeto

- **Caber na cabeça.** O teto é de 10 mil linhas até o grão 8.
- **Uma versão de referência.** A compatibilidade é com o `xnu-12377.121.6` em x86_64, e só com ele.
- **Código próprio.** Nada é copiado ou traduzido do XNU. A origem de cada número está em [PROCEDENCIA.md](PROCEDENCIA.md).

## Licença

[MIT](LICENSE). O Limine, baixado na compilação, tem [licença própria](https://github.com/limine-bootloader/limine/blob/v9.6.7-binary/LICENSE).

Projeto independente, sem vínculo com a Apple. macOS é marca da Apple Inc.
