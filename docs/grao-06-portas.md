# Grão 6: portas e mensagens

**No fim deste grão**, duas tarefas conversam por mensagens, e uma pode dar à outra o direito de falar com uma terceira. É o que faz do XNU um XNU.

> Para ver o código como esta lição descreve, rode `git checkout d67d333` ou [abra no GitHub](https://github.com/charlesmmorais/xerem/tree/d67d333).

Comece vendo funcionar. Rode `./xerem.sh rodar` e, no convite `xerem$`, experimente:

```
conversa
mensagens
portas
```

## O problema

No grão 5, um tubo ligava dois processos, mas só se um fosse parente do outro: as pontas passam de pai para filho, e pronto. Por um tubo também só passam bytes. Quatro perguntas:

1. Como falar com um processo que não é seu parente?
2. Como impedir que qualquer um fale com qualquer um?
3. Como pedir uma resposta?
4. E se quem deveria responder morrer?

O Mach responde a todas com uma ideia só: a **porta**.

## 1. Portas e direitos

Uma porta é uma fila de mensagens guardada no kernel. Nenhum programa a vê. O que um programa tem são **direitos** sobre ela:

- **receber**: só existe um por porta. Quem o tem é o dono;
- **enviar**: pode haver muitos, em muitas tarefas;
- **enviar uma vez**: some depois de usado.

Em [`portas.rs`](../kernel/src/portas.rs), um `Direito` é um valor do Rust que não pode ser copiado, só movido. Quando é descartado, o `drop` faz a conta. Se era o de receber, a porta morre. Se era o último, o lugar dela fica livre. O resto do kernel não precisa se lembrar de liberar portas.

## 2. Nomes

O programa se refere a um direito por um número, o **nome**. Leia [`nomes.rs`](../kernel/src/nomes.rs). Um nome só vale dentro da tarefa: o 0x203 de uma não tem relação com o 0x203 de outra.

Isso é segurança. Conhecer o número de uma porta alheia não serve para nada, e não adianta tentar todos. Só se fala com uma porta tendo recebido o direito de alguém que já o tinha. É o que se chama de **capacidade**.

O byte baixo do nome muda cada vez que o lugar na tabela é usado de novo. Assim, um programa que guardou um nome antigo recebe um erro, em vez de falar por engano com a porta que veio depois.

Quando quem recebe desiste, os direitos de enviar que sobraram viram **nomes mortos**. O programa descobre ao usá-los.

## 3. A mensagem

Toda mensagem começa com seis números, 24 bytes:

| Campo | Ao enviar | Ao receber |
| --- | --- | --- |
| bits | o que fazer com cada direito | que direitos chegaram |
| tamanho | o kernel ignora | em bytes, com o cabeçalho |
| remota | o destino | para onde responder |
| local | onde quero a resposta | por onde chegou |
| voucher | não usamos | não usamos |
| id | o que o programa quiser | o mesmo |

Note a troca: o que era "local" para quem enviou é "remota" para quem recebe. Cada lado lê a mensagem do seu ponto de vista.

Uma só chamada, `mach_msg`, envia, recebe ou faz as duas coisas. Em [`mensagens.rs`](../kernel/src/mensagens.rs), o caminho é sempre este:

1. `montar` copia a mensagem e troca cada **nome** de quem envia pelo **direito** que ele representa;
2. a mensagem espera na fila. Nesse tempo, os direitos pertencem a ela, e não a uma tarefa;
3. `receber` troca cada direito por um **nome** de quem recebe.

Portas também podem ir no corpo. A mensagem avisa com um bit, e o kernel traduz essas posições. O resto do corpo ele copia sem olhar.

A fila guarda cinco mensagens. Com ela cheia, quem envia dorme, a menos que tenha dado um prazo.

## 4. Pedir resposta

O cliente cria uma porta e manda junto com o pedido um direito de **enviar uma vez**. O servidor não precisa saber quem perguntou: responde para a porta que veio na mensagem.

E se o servidor morrer com o pedido na mão? O direito dele é descartado sem uso. O kernel percebe e manda ao cliente um **aviso**, uma mensagem de número 71. Ninguém espera para sempre.

O aviso não pode falhar, nem quando a memória acabou. Por isso não é guardado como mensagem: só contamos quantos há entre uma mensagem e a seguinte.

Pelo mesmo motivo, uma resposta entra até em uma fila cheia. O servidor nunca fica preso por causa de um cliente lento.

## O kernel também é uma tarefa com quem se fala

Cada tarefa tem uma porta que a representa, e quem recebe por ela é o kernel. No Mach, pedir algo sobre uma tarefa é mandar uma mensagem para essa porta. Em [`mach.rs`](../kernel/src/mach.rs) atendemos dois pedidos: ler e trocar a **porta de bootstrap**.

Ela resolve o problema do começo. Um processo novo não conhece ninguém, e sem conhecer ninguém não recebe direito nenhum. Por isso todos nascem com uma porta já conhecida, herdada do pai. O programa [`conversa`](../programas/src/bin/conversa.rs) a usa assim:

1. o pai cria uma porta e a põe como a sua de bootstrap;
2. o filho nasce sem nenhuma outra porta, mas pergunta ao kernel qual é essa;
3. o filho manda um pedido, e o pai responde. Funciona até depois de um `execve`.

Para o que é muito comum há atalhos, chamadas diretas. Entre elas estão `mach_vm_allocate` e `mach_vm_deallocate`, com que um programa pede e devolve memória.

## O que o XNU nos ensinou

Como sempre, os programas rodaram primeiro no XNU. Ele nos corrigiu várias vezes:

- **Um envio que falha por falta de lugar não desfaz tudo.** A mensagem volta para quem enviou, mas com os direitos que o kernel já tinha criado. Quem pediu "crie um direito e envie" fica com o direito.
- **Receber em um espaço pequeno demais perde a mensagem.** Chega só o cabeçalho, e o direito de responder é descartado. Quem esperava a resposta recebe o aviso.
- **Uma recusa não gasta nada.** Se o lugar de resposta é inválido, o direito de enviar ao destino continua com quem chamou. O kernel confere os dois antes de tirar qualquer um.

E duas vezes o erro era do teste. Um deles dava resultados diferentes a cada vez, porque pai e filho escreviam ao mesmo tempo. Outro esperava uma mensagem que nunca viria, e o XNU ficou parado até desistirmos. Agora o programa [`mensagens`](../programas/src/bin/mensagens.rs) sempre espera com prazo.

## Testar os testes

Os 28 programas deram a mesma resposta que no XNU já no primeiro boot com portas. Parecia bom demais. Estragamos o kernel em 21 pontos, um de cada vez, e **onze passaram sem que nenhum teste reclamasse**.

Escrevemos os testes que faltavam e os medimos no XNU. Um deles achou um defeito de verdade: aceitávamos pedir resposta em um nome que já estava morto, e o XNU recusa. Um dos 21 pontos revelou código que não fazia falta, e saiu. Dos outros 20, os testes agora pegam 19. O que resta é a limpeza de um pedido de memória que falha pela metade.

Outro programa, que não ficou no repositório, fez centenas de milhares de chamadas com números ao acaso. O kernel não caiu nem perdeu memória.

## No XNU

Na [versão de referência](https://github.com/apple-oss-distributions/xnu/tree/xnu-12377.121.6):

| Aqui | No XNU |
| --- | --- |
| `portas.rs` | `osfmk/ipc/ipc_port.c` e `ipc_mqueue.c` |
| `nomes.rs` | `osfmk/ipc/ipc_entry.c` e `ipc_right.c` |
| `mensagens.rs` | `osfmk/ipc/mach_msg.c` e `ipc_kmsg.c` |
| as chamadas de `mach.rs` | `osfmk/ipc/mach_kernelrpc.c` |
| `atender_mensagem` | `osfmk/kern/ipc_kobject.c` e `ipc_tt.c`, com código gerado pelo MIG |
| `pedir_memoria` | `osfmk/vm/vm_user.c` |

O que ainda não há aqui:

- **Mandar o direito de receber.** O XNU deixa um serviço inteiro mudar de dono. O Xerém responde que o direito é inválido.
- **Memória dentro da mensagem.** O XNU passa páginas inteiras sem copiar. Aqui uma mensagem precisa caber em uma página.
- **Conjuntos de portas**, para esperar por várias ao mesmo tempo, e **vouchers**.
- **Memória só quando se usa.** `mach_vm_allocate` entrega tudo na hora. No XNU, a página só existe depois do primeiro toque.
- **`mach_msg2`.** É a chamada que a libSystem atual usa. Ficou para quando ela chegar, no grão 9.

Há também uma diferença pequena. Se uma porta de outra tarefa acabou de morrer, o XNU ainda aceita o nome dela como lugar de resposta, até perceber. O Xerém percebe na hora e recusa.

## Exercícios

1. **Não avise.** No fim de `Recepcao::tirar`, em `portas.rs`, tire o `acordar`. Rode os testes. Qual programa para, e quem está esperando por quem?
2. **Fale sozinho.** Mude `LIMITE_DA_FILA` para 2 e rode `mensagens`. Por que ele trava? Nenhum outro processo participa.
3. **A resposta que mente.** Em `somas`, no `conversa.rs`, faça o servidor chamar `port_deallocate` no lugar de responder quando a soma não cabe em 32 bits. O cliente mostra `Ok(0)`. De onde veio esse zero? Corrija `somar`.
4. **Pense.** Se o direito de receber pudesse viajar, alguém poderia mandá-lo para a própria porta. Quem receberia essa mensagem? O que aconteceria com a memória dela?

## Próximo grão

Aqui o pai oferecia um serviço só, e a porta de bootstrap era o próprio serviço. No grão 7 ela passa a ser de um **servidor de nomes**, um programa comum que responde a "onde fica o serviço tal?". É o papel do `launchd`.
