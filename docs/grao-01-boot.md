# Grão 1: boot e porta serial

**No fim deste grão**, um kernel seu assume a máquina e escreve três linhas. São menos de 200 linhas de Rust, sem nenhuma dependência.

> O código mudou depois desta lição. Para vê-lo como ela descreve, rode `git checkout 0ce57c6` ou [abra no GitHub](https://github.com/charlesmmorais/xerem/tree/0ce57c6).

## O problema

Um programa comum nasce em um mundo pronto: alguém já o pôs na memória, criou uma pilha e oferece um `print`. O kernel não tem nada disso. Antes de imprimir, é preciso responder a três perguntas:

1. Quem põe o kernel na memória?
2. Por qual função ele começa?
3. Como mostrar algo sem sistema operacional?

## 1. Quem põe o kernel na memória

O firmware (BIOS ou UEFI) carrega o **Limine**, e o Limine carrega o Xerém. Ele lê o arquivo ELF, copia cada segmento para o endereço pedido e salta para o ponto de entrada.

Os endereços estão em [`kernel/linker.ld`](../kernel/linker.ld). O kernel fica em `0xffffffff80000000`, no topo do espaço de endereços. A metade de baixo fica livre para os programas de usuário.

O arquivo tem três segmentos, cada um só com as permissões de que precisa:

| Segmento | Ler | Escrever | Executar |
| --- | --- | --- | --- |
| `codigo` | sim | não | sim |
| `constantes` | sim | não | não |
| `dados` | sim | sim | não |

Nenhum pode ser escrito e executado ao mesmo tempo. Essa regra volta no grão 2.

## 2. Por onde começa

Começa por `kmain`, em [`kernel/src/main.rs`](../kernel/src/main.rs). O Limine já entrega a CPU em 64 bits, com paginação, uma pilha e as interrupções desligadas.

O tipo de retorno é `!`, "nunca retorna". Não há ninguém para quem voltar.

Kernel e bootloader também precisam combinar a versão do protocolo. Em [`limine.rs`](../kernel/src/limine.rs) deixamos uma marca de três números. Se o Limine aceita a revisão, ele troca o terceiro por zero **antes** de o kernel começar. O compilador não tem como saber disso, e por isso a leitura é volátil.

## 3. Como mostrar algo

Pela porta serial, o dispositivo mais simples do PC. Em [`serial.rs`](../kernel/src/serial.rs), enviar um byte é:

1. perguntar ao chip se ele pode receber;
2. repetir até ele dizer que sim;
3. entregar o byte.

Isso se chama **espera ocupada**. Gasta CPU à toa, mas funciona antes de existir qualquer interrupção, e por isso os kernels usam serial para depurar o próprio boot.

Ao implementar `fmt::Write`, ganhamos a formatação do Rust inteira. Ela vive em `core`, que não depende de sistema operacional.

## No XNU

O XNU resolve os mesmos problemas em escala maior. Abra estes arquivos na [versão de referência](https://github.com/apple-oss-distributions/xnu/tree/xnu-12377.121.6):

| Aqui | No XNU |
| --- | --- |
| `kmain` | `osfmk/x86_64/start.s`, depois `osfmk/i386/i386_init.c` |
| `serial.rs` | `pexpert/i386/pe_serial.c` |
| marca do Limine | `pexpert/pexpert/i386/boot.h` |

Não tente ler tudo. Procure só onde a serial é configurada e compare com `serial::iniciar`.

## Exercícios

1. **Aqueça.** Faça o kernel imprimir o endereço de `kmain` em hexadecimal. Ele confere com o `linker.ld`?
2. **Quebre o acordo.** Troque `REVISAO` por `99` e rode `./xerem.sh testar`. Qual mensagem aparece, e quem a escreveu?
3. **Mude de endereço.** No `linker.ld`, troque `0xffffffff80000000` por `0xffffffff80100000` e compile. O kernel ainda liga? Confira os segmentos com `readelf -lW kernel/target/x86_64-unknown-none/release/xerem`.
4. **Pense.** O que acontece com `enviar` em um computador sem porta serial? Dica: ler uma porta vazia costuma devolver `0xff`.

## Próximo grão

O kernel ainda usa a memória que o Limine arrumou. No grão 2, ele passa a saber quanta memória existe e a montar as próprias tabelas de páginas.
