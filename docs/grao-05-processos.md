# Grão 5: processos e um shell

**No fim deste grão**, você digita comandos em um shell, e cada um vira um processo. O mesmo arquivo do shell roda no XNU e dá a mesma resposta.

> Para ver o código como esta lição descreve, rode `git checkout 97ecc82` ou [abra no GitHub](https://github.com/charlesmmorais/xerem/tree/97ecc82).

Comece brincando. Rode `./xerem.sh rodar` e, no convite `xerem$`, experimente:

```
echo um dois | cat
nulo
argumentos a b c
ajuda
```

## O problema

No grão 4, o kernel rodava um programa de cada vez, escolhido por ele. Agora são os programas que escolhem. Quatro perguntas:

1. Como um processo cria outro?
2. Como o pai fica sabendo que o filho terminou?
3. O que é um arquivo aberto?
4. Como ligar a saída de um programa à entrada de outro?

## 1. Criar em dois passos

O Unix divide a criação de um programa em duas chamadas, o que parece estranho à primeira vista:

- **`fork`** copia o processo atual. Saem dois, no mesmo ponto do mesmo programa;
- **`execve`** troca o programa de um processo, que mantém o número, o pai e os arquivos abertos.

A graça está no intervalo. Entre uma e outra, o filho ainda roda o código do pai e pode arrumar a casa: fechar arquivos, ligar tubos. É só por isso que o shell consegue fazer `|` sem que os programas saibam.

Em [`processos.rs`](../kernel/src/processos.rs), `duplicar` faz uma cópia da memória, dos descritores e do estado dos registradores. A única diferença entre pai e filho é a resposta. No XNU, **os dois recebem um número em `rax`**, e é `rdx` que diz quem é quem: 1 no filho, 0 no pai. O costume de "zero no filho" é obra da libSystem.

`trocar` monta o programa novo inteiro **antes** de desfazer o velho. Se algo der errado no meio, o programa que chamou ainda existe para receber o erro.

### Copiar sem copiar

Quase todo `fork` é seguido de um `execve`, que joga a memória fora. Copiá-la antes seria desperdício. Por isso o filho recebe só as **tabelas** de páginas, que apontam para as mesmas páginas do pai:

1. no `fork`, toda página em que se podia escrever passa a ser só de leitura nos dois, com uma marca nossa nas tabelas;
2. quando um deles escreve, a CPU gera uma falta de página;
3. o kernel vê a marca, copia **aquela** página, devolve a permissão e repete a instrução. O programa não percebe nada.

Isso se chama **cópia na escrita**. Está em `dividir_entradas` e `separar`, de [`tabelas.rs`](../kernel/src/memoria/tabelas.rs). Cada página ganhou um contador de donos, em [`fisica.rs`](../kernel/src/memoria/fisica.rs), e só fica livre quando o último a larga.

O programa [`multidao`](../programas/src/bin/multidao.rs) cria vinte cópias de um processo de 3 MiB. Copiadas por inteiro, passariam de 60 MiB. O kernel o roda com 8.

Há dois detalhes fáceis de esquecer. O pai também perde a permissão de escrever, e a CPU precisa ser avisada. E o próprio kernel pode ser quem escreve, quando um `read` entrega dados em uma página dividida.

O preço é uma falha nova: a memória pode acabar no meio de uma instrução qualquer, sem chamada que possa devolver um erro. Nesse caso o kernel encerra o programa.

## 2. Zumbis

Quando um filho termina, o pai pode querer saber como. Mas talvez só pergunte depois. Por isso o kernel guarda a resposta: o processo morto continua na lista, sem rodar, até alguém chamar `wait4`. É um **zumbi**.

E se o pai morrer antes? O filho fica **órfão** e passa a ser do kernel, que recolhe todos. No macOS, quem adota é o `launchd`, o processo número 1.

## 3. Duas tabelas

Leia [`arquivos.rs`](../kernel/src/arquivos.rs). O número que `open` devolve é uma posição na lista de **descritores** do processo. Ela só aponta para a tabela de **abertos**, que é de todos.

Por que duas? Porque a posição de leitura mora na segunda. Depois de um `fork`, pai e filho têm listas separadas que apontam para o mesmo arquivo aberto. Se o filho lê quatro bytes, o pai continua do quinto.

Terminal, arquivo, tubo e `/dev/null` ficam atrás do mesmo número. Um programa lê e escreve sem saber qual é.

Ainda não há disco: os arquivos são os que o Limine carregou, na pasta `/xerem`, e ninguém pode alterá-los.

## 4. Tubos

Leia [`tubos.rs`](../kernel/src/tubos.rs). Um tubo é uma página usada em círculo. Ler de um tubo vazio faz a thread dormir até alguém escrever; escrever em um cheio, até alguém ler. É o `esperar` e o `acordar` do grão 3.

Como o leitor sabe que acabou? Quando **todos** os descritores do lado de escrita fecham. Daí o cuidado do shell, em [`sh.rs`](../programas/src/bin/sh.rs), de fechar as sobras: uma ponta esquecida aberta deixa o leitor esperando para sempre.

E se ninguém mais vai ler? O kernel encerra quem escreve, com o sinal SIGPIPE.

## O teclado

Em [`terminal.rs`](../kernel/src/terminal.rs), o kernel junta o que se digita e só entrega a linha depois do Enter. Até lá, o Backspace funciona. Nenhum programa precisa saber disso.

## Um furo nos testes

Para saber se os testes servem, estragamos o kernel de propósito e vemos se eles reclamam. Em uma dessas, fizemos o `fork` perder a proteção do código: no filho, as páginas ficavam livres para escrita. **Nenhum teste percebeu.**

O kernel estava certo, mas só por sorte continuaria assim. Acrescentamos ao programa [`filhos`](../programas/src/bin/filhos.rs) um filho que tenta alterar o próprio código e medimos a resposta no XNU.

## Defeitos que passaram

Depois da primeira versão deste grão, uma revisão do código achou problemas que os testes não viam. Cada um virou um teste:

- **Um programa comum derrubava o kernel.** Bastava a memória acabar em um ponto exato do `fork`. Agora `escassez`, em [`demonstracao.rs`](../kernel/src/demonstracao.rs), roda o mesmo programa com uma página livre, depois duas, depois três, até ele conseguir terminar. A memória acaba em todos os pontos possíveis.
- **`wait4` perdia a resposta.** Com um endereço ruim para o status, o kernel devolvia um erro, mas já tinha apagado o filho. No XNU, o pai pode pedir de novo. Agora aqui também.
- **O shell não se recuperava.** Se um `fork` falhasse no meio de uma linha com vários `|`, sobravam tubos abertos e filhos esquecidos. Agora cada ponta de tubo se fecha sozinha ao sair de cena, e os filhos são sempre esperados.
- **Um teste contava com a sorte.** Ele supunha que um laço de 50 milhões de voltas demoraria o bastante. Agora o filho dorme em um tubo até o pai deixar.
- **Sair com 139 parecia o sinal 11**, porque um shell mostra os dois com o mesmo número. O programa [`medir`](../programas/src/bin/medir.rs) pergunta direto ao `wait4`.

A lição: o teste que passa só prova que aquele caminho funciona. Vale perguntar por quais caminhos ninguém passou.

## No XNU

Na [versão de referência](https://github.com/apple-oss-distributions/xnu/tree/xnu-12377.121.6):

| Aqui | No XNU |
| --- | --- |
| `processos::duplicar` | `bsd/kern/kern_fork.c` |
| `processos::trocar` | `bsd/kern/kern_exec.c` |
| `encerrar_atual` e `esperar_filho` | `bsd/kern/kern_exit.c` |
| `Descritores` | `bsd/kern/kern_descrip.c` |
| `tubos.rs` | `bsd/kern/sys_pipe.c` |
| `terminal.rs` | `bsd/kern/tty.c` |
| `Mapa::dividir_com` | `osfmk/vm/vm_map.c`, função `vm_map_fork` |

O XNU usa a mesma ideia de cópia na escrita, mas não nas tabelas de páginas: quem sabe o que está dividido é a camada de cima, o `vm_map`, com seus objetos de memória. Isso permite também ler páginas de arquivos só quando alguém as usa.

Ainda faltam aqui: sinais que um programa manda a outro, grupos de processos, pasta atual, escrita em arquivos e listagem de pastas. Por isso o shell não tem `cd` nem `ls`, e Ctrl+C não interrompe nada.

## Exercícios

1. **Esqueça uma ponta.** Em `executar`, no `sh.rs`, tire o `close(escrita)` do pai e rode `echo a | cat`. O que acontece, e por quê?
2. **Redirecione.** Faça o shell entender `cat < /xerem/ola`. Dica: tudo acontece entre o `fork` e o `execve`.
3. **Conte zumbis.** Escreva um programa que cria filhos e nunca chama `wait4`. Quantos cabem? O que acontece com eles quando o pai termina?
4. **Pense.** A pilha de um programa tem 64 KiB, todos alocados no começo. Com as faltas de página, como você a faria crescer só quando preciso?

## Próximo grão

Até aqui, o Xerém é um Unix pequeno. O que faz dele um XNU é o que vem agora: no grão 6, tarefas conversam por **portas Mach**, e o direito de mandar uma mensagem é algo que se recebe, se guarda e se passa adiante.
