# Grão 3: threads e escalonador

**No fim deste grão**, várias threads se revezam em uma CPU só, mesmo que nenhuma colabore, e duas tarefas usam o mesmo endereço sem se enxergar.

> Para ver o código como esta lição descreve, rode `git checkout 3e67379` ou [abra no GitHub](https://github.com/charlesmmorais/xerem/tree/3e67379).

## O problema

Até aqui o kernel fazia uma coisa só, do começo ao fim. Um sistema faz várias ao mesmo tempo, com poucas CPUs. O truque é trocar depressa entre elas, e isso levanta quatro perguntas:

1. O que é preciso guardar para parar uma execução e continuar depois?
2. Quem obriga uma thread a parar, se ela não quiser?
3. Quem é a próxima?
4. Como esperar sem gastar CPU?

## 1. Uma thread parada é uma pilha

Leia `trocar_pilhas` em [`threads.rs`](../kernel/src/threads.rs). São poucas instruções, e são o coração deste grão:

1. empilhe os registradores da thread atual;
2. guarde o endereço do topo da pilha;
3. aponte `rsp` para a pilha da próxima;
4. desempilhe os registradores dela e execute `ret`.

O `ret` tira o endereço de retorno da pilha. Como a pilha agora é outra, ele volta para onde a **outra** thread tinha parado. Entramos na função por uma thread e saímos por outra.

E uma thread nova, que nunca parou? `criar` monta à mão uma pilha igual à de uma thread parada. Quem a retoma não percebe a diferença.

## 2. O relógio manda

Leia [`relogio.rs`](../kernel/src/relogio.rs). Se dependesse da boa vontade das threads, uma única com um laço infinito travaria tudo. Por isso a CPU é interrompida 100 vezes por segundo.

A interrupção chega pelo mesmo caminho das exceções do grão 2: a CPU salta para `tratar`, que chama `tique`, que chama o escalonador. Se ele escolher outra thread, a atual fica parada **no meio do tratamento da interrupção**. Quando for escolhida de novo, termina o tratamento e volta ao que fazia, sem saber que parou.

O temporizador fica em um dispositivo dentro da própria CPU, o APIC local. Ele conta rápido, mas não diz a que velocidade. Medimos isso uma vez, no boot, contra o PIT, o temporizador do PC original.

### O preço: dados pela metade

Agora uma thread pode ser interrompida em qualquer ponto, inclusive no meio de uma mudança na lista de páginas livres. Por isso `Unico`, em [`unico.rs`](../kernel/src/unico.rs), passou a desligar as interrupções enquanto alguém usa o dado. Com uma CPU só, isso basta. Com duas, não bastaria: a outra continuaria rodando.

## 3. Quem é a próxima

Leia `escolher`. A regra tem duas partes:

- ganha a thread pronta de **maior prioridade**;
- entre iguais, ganha a que vem **depois da atual**, e assim todas têm a sua vez.

As prioridades seguem a escala do XNU, de 0 a 127, em que 31 é o normal. A thread **ociosa** tem prioridade 0 e está sempre pronta. Quando só resta ela, a CPU dorme até o próximo tique.

## 4. Esperar sem gastar

`esperar` marca a thread como parada à espera de um evento e chama o escalonador. `acordar` anuncia o evento. Enquanto isso, a thread não disputa a CPU.

Há uma armadilha clássica aqui, o **despertar perdido**:

1. a thread confere a condição, que ainda é falsa;
2. o evento acontece, e ninguém está esperando;
3. a thread dorme, à espera de algo que já passou.

Ela dormiria para sempre. Para evitar isso, conferir e dormir acontecem com as interrupções desligadas, sem espaço para o passo 2 entre eles.

## Tarefas

No Mach, uma **tarefa** não executa nada. Ela é dona dos recursos, e as threads executam dentro dela. Um processo do macOS é uma tarefa do Mach com uma camada BSD por cima.

Em [`tarefas.rs`](../kernel/src/tarefas.rs), cada tarefa tem as próprias tabelas de páginas. A metade de baixo é só dela. A de cima é a do kernel, igual em todas, e por isso o kernel pode trocar de mapa sem perder o próprio código de vista.

A demonstração põe duas tarefas para escrever em `0x400000`. Cada uma lê de volta o que escreveu, porque o mesmo endereço leva a páginas diferentes.

## No XNU

Na [versão de referência](https://github.com/apple-oss-distributions/xnu/tree/xnu-12377.121.6):

| Aqui | No XNU |
| --- | --- |
| `trocar_pilhas` | `osfmk/x86_64/cswitch.s` |
| `escalonar` | `osfmk/kern/sched_prim.c`, funções `thread_block` e `thread_invoke` |
| `escolher` | o mesmo arquivo, função `thread_select` |
| `esperar` e `acordar` | o mesmo arquivo, `assert_wait` e `thread_wakeup_prim` |
| `tique` e o fim da vez | `osfmk/kern/priority.c`, função `thread_quantum_expire` |
| `relogio::iniciar` | `osfmk/i386/lapic_native.c`, função `lapic_config_timer` |
| prioridades | `osfmk/kern/sched.h` |
| `Tarefa::nova` | `osfmk/kern/task.c`, função `task_create_internal` |

Duas diferenças importantes. O XNU divide a espera em dois passos, `assert_wait` e `thread_block`, para poder soltar travas entre um e outro. E ele reduz a prioridade de quem usa muita CPU; aqui ela é fixa, com a consequência que você verá no exercício 2.

## Exercícios

1. **Cale o relógio.** Apague a linha de `tique` que escreve em `FIM_DA_INTERRUPCAO`. Em que ponto o kernel para, e por quê?
2. **Crie um tirano.** Em `revezamento`, dê à thread 1 a prioridade `NORMAL + 1`. Quantas trocas acontecem? Como o XNU evita isso?
3. **Esqueça o mapa.** Apague a chamada a `trocar_mapa` em `escalonar`. Explique a mensagem de pânico.
4. **Pense.** O que mudaria em `Unico` se houvesse duas CPUs?

## Próximo grão

As threads ainda são funções do próprio kernel e podem tudo. No grão 4, o Xerém carrega um arquivo Mach-O de verdade, o executa sem privilégios e atende às suas chamadas. Os programas já estão prontos em [`programas/`](../programas/README.md).
