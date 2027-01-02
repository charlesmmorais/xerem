# Programas

Executáveis Mach-O estáticos que precisam dar o mesmo resultado no XNU e no Xerém. São eles que definem, na prática, o que "compatível" quer dizer aqui.

| Programa | O que confere | Resultado no XNU |
| --- | --- | --- |
| `ola` | `write` e `exit` | escreve "Olá de um Mach-O estático" e sai com 7 |
| `argumentos` | a pilha que o kernel prepara | escreve o próprio caminho e sai com 1 |
| `conta` | registradores intactos após muitas interrupções | sai com 0 |
| `erro` | descritor que não existe | sai com 9 (EBADF) |
| `ponteiro` | endereço que não existe | sai com 14 (EFAULT) |
| `espia` | pedir ao kernel que mostre a própria memória | sai com 14 (EFAULT) |
| `desconhecida` | chamada que não existe | sinal 12 (SIGSYS) |
| `desconhecida-mach` | o mesmo, na classe Mach | sinal 12 (SIGSYS) |
| `nulo` | ler o endereço zero | sinal 11 (SIGSEGV) |
| `codigo` | escrever no próprio código | sinal 10 (SIGBUS) |
| `kernel` | ler a memória do kernel | sinal 11 (SIGSEGV) |
| `privilegio` | executar uma instrução só do kernel | sinal 11 (SIGSEGV) |

Os de cima são em assembly e testam uma coisa só. Os de baixo são em Rust, em [`src/bin`](src/bin), sobre uma [biblioteca mínima](src/lib.rs) que faz as chamadas ao kernel sem a libSystem:

| Programa | O que é |
| --- | --- |
| `sh`, `echo`, `cat` | um shell mínimo e dois utilitários |
| `filhos` | `fork` e `wait4`: cópia da memória, status, erros |
| `multidao` | vinte cópias de um processo grande, cada uma com as suas mudanças |
| `portas` | nomes, direitos e quantas vezes temos cada um |
| `mensagens` | `mach_msg` de uma tarefa para ela mesma: filas, prazos, erros, portas no corpo |
| `conversa` | duas tarefas que se falam, e uma que morre sem responder |
| `conjuntos` | esperar por várias portas ao mesmo tempo |
| `mudanca` | o direito de receber que muda de dono, volta sozinho ou fecha um círculo |
| `iniciador` | o primeiro programa, no papel do `launchd`: guarda as portas dos serviços e os inicia quando alguém pede |
| `soma` | um serviço, que só roda a pedido do iniciador |
| `servicos` | um cliente, que acha serviços pelo nome, os derruba e pede de novo |
| `paginas` | `mach_vm_allocate` e `mach_vm_deallocate` |
| `limites` | chega ao máximo de tubos, de portas e de processos e confere que tudo volta ao normal |
| `troca` | `execve`: argumentos, programa que não existe, endereços ruins |
| `arquivo` | `open`, `read`, `lseek`, `dup2` e `close` |
| `tubo` | `pipe`: espera dos dois lados, fim da entrada, SIGPIPE |
| `roteiro` | dita comandos ao shell e mostra o que ele respondeu |
| `medir` | roda outro programa e diz se ele saiu ou foi encerrado por um sinal |
| `economico` | usa de tudo um pouco, para o kernel rodá-lo com a memória no fim |

```sh
./programas/montar.sh     # gera os binários em build/programas
./programas/gabarito.sh   # roda no XNU de verdade e compara com esperado.txt
./xerem.sh testar         # roda no Xerém e compara com o mesmo arquivo
```

O gabarito usa o [PureDarwin 2026.12](https://puredarwin.org/handbook/release-notes/2026.12.html), que traz um kernel compilado do `xnu-12377.121.6`, a nossa versão de referência. Cada linha de `esperado.txt` tem o nome do programa, como ele terminou e o md5 do que escreveu.

## O que isto prova, e o que não prova

- **Prova** que o XNU de produção, em x86_64, aceita um Mach-O estático feito à mão, sem dyld e sem assinatura.
- **Não prova** que o macOS da Apple aceita o mesmo arquivo. Ele tem camadas de segurança que o PureDarwin não tem.
- O PureDarwin faz pequenas mudanças no kernel. Comparamos o carregador e a entrada de syscalls com o original: as mudanças não tocam nas regras testadas aqui.

## De ELF a Mach-O

Os montadores e compiladores do Linux produzem ELF. [`macho.py`](macho.py) converte para Mach-O, sem ferramentas da Apple. Bastam três tipos de comando:

1. `__PAGEZERO` reserva os 4 GiB de baixo, para um ponteiro nulo falhar.
2. Cada segmento leva um trecho do arquivo para a memória, com a sua permissão.
3. `LC_UNIXTHREAD` diz por qual endereço começar.

Depois do gabarito, o texto que cada programa escreveu no XNU fica em `build/gabarito/textos.txt`. O console do PureDarwin estraga os acentos ali; a comparação usa o md5, calculado antes disso.
