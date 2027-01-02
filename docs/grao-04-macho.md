# Grão 4: o primeiro programa

**No fim deste grão**, o Xerém roda arquivos Mach-O sem confiar neles e responde como o XNU. É aqui que a palavra "compatível" começa a valer.

> Para ver o código como esta lição descreve, rode `git checkout 827365f` ou [abra no GitHub](https://github.com/charlesmmorais/xerem/tree/827365f).

## O problema

Até aqui, todo o código em execução era nosso. Um programa vem de fora: pode ter erros ou más intenções. O kernel precisa deixá-lo trabalhar sem lhe dar poder. São quatro perguntas:

1. Como um arquivo vira um programa na memória?
2. Como passar a CPU a ele sem passar os privilégios?
3. Como ele pede algo ao kernel?
4. O que fazer quando ele se comporta mal?

## 1. Do arquivo à memória

Leia [`macho.rs`](../kernel/src/macho.rs). Um Mach-O começa com um cabeçalho e uma lista de **comandos**. Para um programa estático, dois bastam:

- `LC_SEGMENT_64`: ponha este trecho do arquivo neste endereço, com esta permissão;
- `LC_UNIXTHREAD`: comece com os registradores assim. O que importa é `rip`, a primeira instrução.

O leitor trata **todo número do arquivo como suspeito**. Um tamanho pode apontar para fora do arquivo, e uma soma pode dar a volta. Repare que ele nunca usa um índice sem passar por `trecho`, que confere os limites e devolve um erro.

Ainda não há disco. O Limine deixa os programas na memória, e o kernel os encontra por `limine::arquivos`.

### O que o programa encontra

O kernel também prepara a pilha, em `montar_pilha`, de [`processos.rs`](../kernel/src/processos.rs). No topo está a quantidade de argumentos, seguida do endereço de cada um. É de lá que sai o `argc` e o `argv` de todo programa em C.

## 2. Passar a CPU, não os privilégios

Os dois bits de baixo do registrador `cs` dizem o privilégio: 0 é o kernel, 3 é um programa. Não existe uma instrução "baixe o privilégio e salte". Existe a de **voltar de uma interrupção**, que restaura `cs` junto com o resto.

Então fingimos. `entrar_no_programa` monta o estado de um programa que teria sido interrompido na primeira instrução e "volta" para ele.

A partir daí, a CPU protege o kernel sozinha. As páginas da metade de baixo são marcadas como de usuário, e as de cima não. Um programa que tente ler o kernel recebe uma falta de página, mesmo com o kernel mapeado ali.

## 3. A porta de entrada

O programa põe o número do pedido em `rax` e executa `syscall`. A CPU salta para `entrada_de_chamada`, em [`excecoes.rs`](../kernel/src/excecoes.rs), já com privilégio de kernel.

Há uma pegadinha: a instrução **não troca de pilha**. Chegamos ao kernel com `rsp` ainda sob controle do programa, que pode ter posto ali qualquer valor. Por isso as primeiras instruções só guardam o `rsp` antigo e carregam o nosso. Depois montamos na pilha um quadro igual ao das exceções, e o resto do caminho é o mesmo.

[`chamadas.rs`](../kernel/src/chamadas.rs) lê o número e decide. A resposta vai em `rax`. Em caso de erro, o XNU liga a **flag de carry** e põe em `rax` o número do erro; fazemos igual.

### O ponteiro malicioso

`write` recebe um endereço e escreve o que há nele. O que acontece se o programa passar um endereço **do kernel**?

O programa não pode ler aquela memória, mas o kernel pode. Se ele obedecer, entrega seus segredos na saída padrão. Por isso `copiar_do_usuario` faz duas coisas, nesta ordem:

1. confere se o trecho todo está na parte dos programas;
2. copia com a tabela de recuperação do grão 2, para o caso de não haver página ali.

O programa [`espia.s`](../programas/espia.s) tenta exatamente esse golpe.

## 4. Quando ele se comporta mal

Um erro no kernel é pânico. Um erro em um programa é problema só dele. `tratar` olha o privilégio guardado em `cs`: se a exceção veio de um programa, o processo termina com um **sinal**, e o kernel segue.

Qual sinal? Aqui a intuição engana, e o gabarito decide:

| O programa... | Termina com |
| --- | --- |
| lê o endereço zero | SIGSEGV (139) |
| escreve no próprio código | SIGBUS (138) |
| lê a memória do kernel | SIGSEGV (139) |
| executa uma instrução proibida | SIGSEGV (139) |
| faz uma chamada que não existe | SIGSYS (140) |

O número entre parênteses é o que um shell mostra: 128 mais o sinal.

## Duas suposições erradas

Escrevemos os programas de teste antes do kernel e os rodamos no XNU primeiro. Valeu a pena. Achávamos que:

- **a pilha começava em múltiplo de 16.** O XNU só garante 8. O valor depende de quantas variáveis de ambiente existem, e naquele dia não deu 16;
- **uma instrução proibida dava SIGBUS.** Dá SIGSEGV.

Se o gabarito fosse a nossa opinião, o Xerém teria passado nos testes e estaria errado.

## No XNU

Na [versão de referência](https://github.com/apple-oss-distributions/xnu/tree/xnu-12377.121.6):

| Aqui | No XNU |
| --- | --- |
| `macho::ler` | `bsd/kern/mach_loader.c`, função `parse_machfile` |
| `montar_pilha` | `bsd/kern/kern_exec.c`, função `exec_copyout_strings` |
| `entrada_de_chamada` | `osfmk/x86_64/idt64.s` |
| `chamadas::tratar` | `bsd/dev/i386/systemcalls.c`, função `unix_syscall64` |
| `copiar_do_usuario` | `osfmk/x86_64/copyio.c` |
| `sinal_para` | `osfmk/i386/trap.c` e `bsd/uxkern/ux_exception.c` |

O que ainda falta em relação a ele: o XNU aloca a pilha aos poucos, sorteia endereços para dificultar ataques e preserva os registradores de ponto flutuante. No Xerém, um programa que use ponto flutuante ou SSE ainda não funciona.

## Exercícios

1. **Abra a porta.** Em `copiar_do_usuario`, tire a comparação com `LIMITE_DO_USUARIO` e rode `./xerem.sh testar`. O que o `espia` conseguiu?
2. **Disseque.** Rode `./programas/montar.sh` e depois `xxd build/programas/ola | head -24`. Ache o número mágico, os dois segmentos e o `rip` inicial. O leitor do kernel é o seu mapa.
3. **Acrescente uma chamada.** Implemente `getpid`, a BSD número 20. O que precisa mudar em `processos.rs`?
4. **Pense.** `entrada_de_chamada` guarda o `rsp` do programa em um lugar fixo. Por que isso quebraria com duas CPUs?

## Próximo grão

O kernel só roda um programa de cada vez, e todos vêm prontos do bootloader. No grão 5, um programa cria outro com `fork`, troca-se por outro com `execve` e espera o filho terminar. É o que falta para um shell.
