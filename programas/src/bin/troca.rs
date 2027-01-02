//! execve: o mesmo processo, outro programa.
#![no_std]
#![no_main]

use core::ffi::{CStr, c_char};
use core::ptr::null;
use programas::{Argumentos, Lado, execve, fork, println, sair, wait4};

programas::principal!(principal);

fn principal(_: Argumentos) -> u8 {
    rodar(c"/xerem/echo", &[c"echo", c"um", c"", c"tres"]);
    rodar(c"/xerem/argumentos", &[c"nome qualquer", c"b", c"c"]);
    rodar(c"/xerem/nulo", &[c"nulo"]);

    let invalido = 0x10 as *const c_char;
    // SAFETY: as listas terminam em nulo. Os endereços inválidos são de
    // propósito: queremos ver o kernel recusá-los.
    unsafe {
        let erro = execve(c"/xerem/nao-existe".as_ptr(), [null()].as_ptr());
        println!("não existe: {erro:?}");
        println!("caminho inválido: {:?}", execve(invalido, [null()].as_ptr()));
        let echo = c"/xerem/echo".as_ptr();
        println!("lista inválida: {:?}", execve(echo, invalido.cast()));
        println!("argumento inválido: {:?}", execve(echo, [invalido, null()].as_ptr()));
    }
    println!("continuo sendo o mesmo programa");
    0
}

fn rodar(caminho: &CStr, argumentos: &[&CStr]) {
    let filho = match fork().unwrap() {
        Lado::Filho => {
            let mut lista = [null(); 8];
            for (lugar, argumento) in lista.iter_mut().zip(argumentos) {
                *lugar = argumento.as_ptr();
            }
            // SAFETY: a lista tem espaço de sobra, então termina em nulo.
            let erro = unsafe { execve(caminho.as_ptr(), lista.as_ptr()) };
            println!("execve falhou: {erro:?}");
            sair(100)
        }
        Lado::Pai(pid) => pid,
    };
    let (_, status) = wait4(filho, 0).unwrap();
    println!("<- {} terminou com {:#x}", caminho.to_str().unwrap(), status.0);
}
