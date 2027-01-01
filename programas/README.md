# Programas de teste

Executáveis Mach-O estáticos que precisam dar o mesmo resultado no XNU e no Xerém. São eles que definem, na prática, o que "compatível" quer dizer aqui.

| Programa | O que confere | Resultado no XNU |
| --- | --- | --- |
| `ola.s` | `write` e `exit` | escreve "Olá de um Mach-O estático" e sai com 7 |
| `erro.s` | como o kernel avisa um erro | não escreve nada e sai com 9 (EBADF) |

```sh
./programas/montar.sh     # gera os binários em build/programas
./programas/gabarito.sh   # roda no XNU de verdade e compara com esperado.txt
```

O gabarito usa o [PureDarwin 2026.12](https://puredarwin.org/handbook/release-notes/2026.12.html), que traz um kernel compilado do `xnu-12377.121.6`, a nossa versão de referência. Cada linha de `esperado.txt` tem o nome do programa, o código de saída e o md5 do que ele escreveu.

## O que isto prova, e o que não prova

- **Prova** que o XNU de produção, em x86_64, aceita um Mach-O estático feito à mão, sem dyld e sem assinatura.
- **Não prova** que o macOS da Apple aceita o mesmo arquivo. Ele tem camadas de segurança que o PureDarwin não tem.
- O PureDarwin faz pequenas mudanças no kernel. Comparamos o carregador e a entrada de syscalls com o original: as mudanças não tocam nas regras testadas aqui.

## Um Mach-O mínimo

[`macho.py`](macho.py) escreve o arquivo inteiro, sem compilador da Apple. Bastam três comandos:

1. `__PAGEZERO` reserva os 4 GiB de baixo, para um ponteiro nulo falhar.
2. `__TEXT` leva o arquivo para a memória, com permissão de ler e executar.
3. `LC_UNIXTHREAD` diz por qual endereço começar.
