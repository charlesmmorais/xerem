# Grão 2: memória

**No fim deste grão**, o kernel sabe quanta RAM existe, usa as próprias tabelas de páginas e sobrevive a um acesso inválido.

> Para ver o código como esta lição descreve, rode `git checkout d8a981d` ou [abra no GitHub](https://github.com/charlesmmorais/xerem/tree/d8a981d).

## O problema

No grão 1, tudo o que o kernel usava tinha sido arrumado pelo Limine: as tabelas de páginas, a pilha, até o que acontece em caso de erro. Um kernel que não controla a própria memória não pode dar memória a ninguém. Precisamos responder a quatro perguntas:

1. O que acontece quando um acesso dá errado?
2. Quais páginas de RAM estão livres?
3. Como um endereço virtual chega a uma página?
4. Como testar um endereço sem cair se ele for ruim?

## 1. Quando dá errado

Leia [`excecoes.rs`](../kernel/src/excecoes.rs). Começamos por aqui porque vamos errar, e sem tratar exceções cada erro vira um reinício mudo da máquina.

Quando uma instrução falha, a CPU guarda onde estava e consulta a **IDT**, uma tabela nossa que diz para onde saltar. Cada entrada empilha o número da exceção, salva os registradores e chama a função `tratar`, em Rust.

A mais importante é a **falta de página** (número 14). O registrador `cr2` diz qual endereço causou o problema, e o código de erro diz se a página não existia ou se não permitia aquilo.

E se a pilha estourar? Aí não há onde guardar nada, e a CPU gera uma **falta dupla**. Para ela reservamos uma pilha de emergência, registrada na TSS, em [`segmentos.rs`](../kernel/src/segmentos.rs).

## 2. Páginas livres

Leia [`memoria/fisica.rs`](../kernel/src/memoria/fisica.rs). A RAM é dividida em páginas de 4096 bytes, e o Limine informa quais trechos estão livres.

Guardamos as páginas livres em uma lista encadeada. O truque é onde ficam os elos: **dentro das próprias páginas livres**, que não estão sendo usadas para nada. A lista inteira custa só dois números.

Toda página é zerada antes de ser entregue. Mais adiante, isso vai impedir que um programa leia o que outro deixou.

## 3. Do virtual ao físico

Leia [`memoria/tabelas.rs`](../kernel/src/memoria/tabelas.rs). Nenhum programa usa endereços físicos, nem o kernel. A CPU traduz cada acesso em quatro passos:

| Bits do endereço | Servem para |
| --- | --- |
| 47 a 39 | escolher a entrada na tabela do nível 4 |
| 38 a 30 | escolher a entrada no nível 3 |
| 29 a 21 | escolher a entrada no nível 2 |
| 20 a 12 | escolher a entrada no nível 1, que aponta para a página |
| 11 a 0 | a posição dentro da página |

Cada nível usa 9 bits, e por isso cada tabela tem 512 entradas.

Em [`memoria/mod.rs`](../kernel/src/memoria/mod.rs), montamos o mapa do kernel com três partes:

- **A janela física.** Toda a RAM livre aparece a partir de um endereço alto. É por ela que o kernel alcança uma página da qual só sabe o endereço físico.
- **O próprio kernel.** O código não pode ser escrito, e os dados não podem ser executados.
- **Uma pilha nova.** A página logo abaixo fica sem mapear. Essa **página de guarda** transforma um estouro silencioso em um erro claro.

O kernel fica de fora da janela física. Se aparecesse lá, seu código poderia ser alterado pelo endereço da janela, e a proteção do outro lado não valeria nada.

### A CPU tem memória

Consultar quatro tabelas a cada acesso seria lento, então a CPU guarda as traduções recentes na **TLB**. Ela não percebe quando mudamos uma tabela. Por isso `desmapear` termina com `invlpg`, que manda esquecer aquele endereço.

## 4. Experimentar sem cair

`experimentar_leitura` lê um endereço qualquer e devolve um erro se a CPU recusar. Como isso é possível, se a falta acontece no meio de uma instrução?

Com uma **tabela de recuperação**. Ela tem pares: "se a instrução em A falhar, continue em B". Quando ocorre uma falta de página, `tratar` procura na tabela o endereço da instrução. Se achar, troca o `rip` salvo e retorna. A CPU segue em B como se nada tivesse acontecido. Se não achar, é um erro de verdade, e o kernel para.

Isto vai ser essencial no grão 4. Quando um programa chamar `write`, ele vai passar um ponteiro, e o kernel não pode confiar nele.

## Um erro que cometemos

Na primeira versão, o kernel ligava as tabelas novas e morria ao imprimir um número. O compilador tinha criado uma seção `.got`, que o `linker.ld` não citava. O linker a pôs depois da marca `dados_fim`, e o kernel, que usa essa marca para mapear a si mesmo, a deixou de fora.

Corrigir foi uma linha. Para não acontecer de novo, `.cargo/config.toml` agora pede `--orphan-handling=error`: seção não citada impede a compilação.

## No XNU

Na [versão de referência](https://github.com/apple-oss-distributions/xnu/tree/xnu-12377.121.6):

| Aqui | No XNU |
| --- | --- |
| `excecoes.rs`, entradas em assembly | `osfmk/x86_64/idt64.s` |
| `tratar` e a tabela de recuperação | `osfmk/i386/trap.c`, função `find_recovery_entry` |
| `segmentos.rs` | `osfmk/i386/mp_desc.c` |
| `fisica::alocar` | `osfmk/vm/vm_resident.c`, função `vm_page_grab_options` |
| `Mapa::mapear` | `osfmk/i386/pmap_x86_common.c`, função `pmap_enter` |
| página de guarda da pilha | `osfmk/kern/stack.c` |

O XNU tem ainda uma camada acima do `pmap`, o `vm_map`, que sabe o que cada trecho de um processo significa. Ela só faz sentido quando houver processos, e chega aqui junto com eles.

## Exercícios

1. **Conheça a máquina.** Imprima base, tamanho e tipo de cada região de `limine::regioes()`. Quanta memória ainda está com o bootloader?
2. **Tire o lembrete.** Apague a chamada a `esquecer_traducao` em `desmapear` e rode `./xerem.sh testar`. Qual conferência falha, e por quê?
3. **Libere duas vezes.** Depois de `fisica::liberar(pagina)`, libere a mesma página de novo e então aloque duas. Compare os endereços. Por que os testes não perceberam?
4. **Pense.** Mapear 5 GiB de 4 em 4 KiB gasta quanto em tabelas? Procure "páginas de 2 MiB" no manual e estime o novo gasto.

## Próximo grão

O kernel ainda faz uma coisa só, do começo ao fim. No grão 3, ele ganha um relógio, e várias threads passam a se revezar.
