//! Dita comandos a um shell, como faria alguém no teclado.
#![no_std]
#![no_main]

use core::ptr::null;
use programas::{
    Argumentos, Lado, QUALQUER, close, dup2, execve, fork, pipe, println, wait4, write,
};

programas::principal!(principal);

const COMANDOS: &str = "\
echo oi, mundo
   echo   espaços    a mais

ola
nulo
nao-existe
argumentos a b c
echo um dois | cat
echo atravessou três tubos | cat | cat | cat
nulo | echo quem conta é o último
echo |
cat /xerem/nao-existe
sh
echo de dentro de outro shell
exit 3
exit 4
echo nunca chega aqui
";

fn principal(_: Argumentos) -> u8 {
    let (leitura, escrita) = pipe().unwrap();
    if let Lado::Filho = fork().unwrap() {
        dup2(leitura, 0).unwrap();
        close(leitura).unwrap();
        close(escrita).unwrap();
        // SAFETY: a lista termina em nulo.
        let erro = unsafe { execve(c"/xerem/sh".as_ptr(), [c"sh".as_ptr(), null()].as_ptr()) };
        println!("execve falhou: {erro:?}");
        return 100;
    }
    close(leitura).unwrap();
    write(escrita, COMANDOS.as_bytes()).unwrap();
    close(escrita).unwrap();
    let (_, status) = wait4(QUALQUER, 0).unwrap();
    println!("\no shell saiu com {:?}", status.codigo());
    0
}
