# Grão 7: serviços com nome

**No fim deste grão**, um programa pede "quero o serviço soma" e recebe uma porta. O serviço pode nem estar rodando. Pode até cair no meio do trabalho, e a porta continua valendo.

> Para ver o código como esta lição descreve, rode `git checkout 44fe55e` ou [abra no GitHub](https://github.com/charlesmmorais/xerem/tree/44fe55e).

Comece vendo funcionar. Rode `./xerem.sh rodar` e, no convite `xerem$`, digite:

```
servicos cliente
```

## O problema

No grão 6, o filho achava o pai pela porta de bootstrap, e ela era o próprio serviço. Com dez serviços, isso não basta. Quatro perguntas:

1. Como achar um serviço pelo nome?
2. Quem inicia os serviços, e quando?
3. E se um serviço cair com pedidos na fila?
4. Como um programa só cuida de muitas portas?

No macOS, quem resolve isso é o `launchd`. Ele é um programa comum, o primeiro a rodar. O nosso se chama [`iniciador`](../programas/src/bin/iniciador.rs) e tem umas 250 linhas.

O mais interessante é o que **não** mudou: o kernel não sabe o que é um serviço, nem que eles têm nomes. Ele só ganhou três mecanismos pequenos.

## 1. A porta que muda de dono

Até aqui, só direitos de enviar viajavam. Agora o direito de **receber** também pode ir em uma mensagem. Quando chega, quem o recebeu passa a ser o dono da porta, com a fila e tudo.

Quem tinha direitos de enviar não percebe nada. A porta é a mesma; só mudou quem está do outro lado.

### O círculo

E se alguém puser uma porta **na fila dela mesma**? Para recebê-la, seria preciso já tê-la. Ninguém mais a alcançaria, e a memória ficaria presa para sempre. Com duas portas, uma na fila da outra, acontece o mesmo.

Por isso cada porta em viagem sabe para onde vai. Antes de aceitar a mensagem, `viajar`, em [`portas.rs`](../kernel/src/portas.rs), segue esse caminho. Se ele volta ao começo, o kernel destrói a mensagem e as portas dentro dela.

### A pilha de caixas

Há outro perigo. Uma porta pode estar na fila de outra, que está na fila de outra, e assim por cem portas. Ao descartar a de fora, todas caem. O jeito natural de escrever isso é uma função que chama a si mesma, e cem chamadas dessas cabem mal nos 16 KiB de pilha de uma thread do kernel. Um programa comum escolheria a profundidade.

`encerrar` anota o que falta em um número de 128 bits, um para cada porta, e faz uma de cada vez.

## 2. A porta que volta

O dono de uma porta pode fazer um pedido ao kernel: "quando alguém descartar o direito de receber dela, não a mate; mande-o para mim". O direito chega em uma mensagem de número 69.

Serve mesmo se o programa que a tinha caiu, porque ao terminar ele descarta tudo. **E a fila vem junto**: os pedidos que ele não leu continuam ali.

A mensagem da devolução já fica pronta na hora do pedido. Se o kernel deixasse para montá-la depois, poderia faltar memória justo quando ninguém pode receber um erro.

## 3. Conjuntos

O iniciador precisa esperar por pedidos em várias portas ao mesmo tempo. Um **conjunto** é um nome do qual só se recebe: o que chegar em qualquer das portas dele serve.

Se várias têm mensagens, uma de cada, em rodízio. Assim, uma porta muito procurada não cala as outras.

## Juntando tudo

Siga o que acontece no primeiro pedido de soma:

1. O iniciador cria a porta do serviço assim que começa, e a põe no conjunto. Não há serviço nenhum rodando.
2. O cliente procura "soma" e recebe um direito de enviar. Manda o pedido, que fica na fila.
3. O conjunto avisa o iniciador. Ele só **espia**: pergunta de que porta é a mensagem, sem tirá-la de lá.
4. Ele inicia o programa `soma`, que pede para assumir a porta. O iniciador pede ao kernel a devolução e entrega o direito de receber.
5. O serviço encontra o pedido na fila e responde direto ao cliente.

Depois de um segundo sem pedidos, o serviço termina. A porta volta, e o próximo pedido o faz começar de novo. Por isso um sistema pode oferecer centenas de serviços sem que todos ocupem memória.

Se ele **cai**, é igual. Só se perde o pedido que ele já tinha lido, e o cliente recebe o aviso 71, do grão 6.

Um detalhe: se um pedido chega no instante em que o serviço desiste de esperar, ninguém precisa se preocupar. A porta volta com ele dentro.

### O vigia

O iniciador também precisa saber quando um programa termina sem ter assumido a porta. Mas `wait4` espera por filhos, e `mach_msg` por mensagens. Não dá para parar nos dois.

A saída foi transformar uma coisa na outra. Cada programa tem um **vigia**, um processo que só faz `wait4` e depois conta o resultado por mensagem. O `launchd` não precisa disso: usa o `kqueue`, que espera por eventos de todo tipo e que não temos.

## O que o XNU nos ensinou

- **O rodízio é de verdade.** A ordem em que um conjunto entrega as mensagens não é a de chegada. Medimos e fizemos igual.
- **Um pedido recusado também gasta.** Pedir a devolução com um argumento errado consome o direito de avisar, e quem receberia o aviso fica sabendo.
- **Endereço ruim tem um código próprio.** No grão 6, tínhamos suposto outro e não medimos. Estava errado em duas chamadas. Está corrigido.

Nos testes, estragamos 18 pontos do código novo. Seis passaram sem que ninguém reclamasse. Escrevemos testes para cinco, e foi um deles que achou o código de erro trocado. O sexto não muda nenhum resultado: só evita trabalho repetido.

## No XNU

Na [versão de referência](https://github.com/apple-oss-distributions/xnu/tree/xnu-12377.121.6):

| Aqui | No XNU |
| --- | --- |
| `Direito::viajar` | `osfmk/ipc/ipc_port.c`, função `ipc_port_check_circularity` |
| `pedir_aviso` | `osfmk/ipc/mach_port.c`, função `mach_port_request_notification` |
| `devolver` | `osfmk/ipc/ipc_notify.c` |
| conjuntos | `osfmk/ipc/ipc_pset.c` |
| `iniciador` | fora do kernel: o `launchd`, que hoje é fechado |

O que é diferente ou ainda falta:

- **O protocolo é nosso.** As mensagens do `iniciador` não são as do `launchd`. Um programa do macOS não acharia serviços aqui.
- **Qualquer um pode assumir um serviço.** O `launchd` confere quem está pedindo. Nós, não. Veja o exercício 2.
- **Não há freio.** Um serviço que cai sempre é reiniciado sempre. O `launchd` espera alguns segundos entre uma vez e outra.
- **Os outros avisos**, como o de que não sobrou ninguém com direito de enviar.

## Exercícios

1. **Espie demais.** Em `acordar`, no `iniciador.rs`, tire o `port_extract_member`. O primeiro pedido já dá errado. Por quê? Dica: o que o conjunto responde enquanto o serviço está começando?
2. **Roube um serviço.** Mude `PACIENCIA_MS`, no `soma.rs`, para 0 e rode `servicos`. Ele trava logo depois de "tomar o lugar dele". Quem ficou com a porta? Para quem o cliente está mandando os pedidos?
3. **Ponha um freio.** No `soma.rs`, termine logo depois de assumir a porta, sem ler nada. O iniciador o reinicia sem parar. Faça-o desistir depois de cinco vezes.
4. **Pense.** O iniciador caiu. O que acontece com os serviços que estão rodando? E com quem procurar um serviço depois? O que o macOS faz quando o `launchd` termina?

## Próximo grão

Tudo o que o Xerém lê ainda vem pronto, carregado no boot. No grão 8 ele ganha um **disco**. E a pergunta passa a ser onde mora o driver, e como os programas falam com ele.
