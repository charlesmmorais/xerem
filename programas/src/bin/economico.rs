//! Usa de tudo um pouco, em silêncio, e aceita qualquer recusa.
//!
//! O kernel o roda muitas vezes, cada vez com um pouco mais de memória, para
//! que ela acabe em todos os pontos possíveis.
#![no_std]
#![no_main]

use core::ptr::null;
use programas::{Argumentos, Errno, Lado, QUALQUER, close, execve, fork, pipe, sair, wait4};

programas::principal!(principal);

fn principal(_: Argumentos) -> u8 {
    tentar().is_err() as u8
}

fn tentar() -> Result<(), Errno> {
    let (leitura, escrita) = pipe()?;
    if let Lado::Filho = fork()? {
        let cat = c"/xerem/cat".as_ptr();
        // SAFETY: a lista termina em nulo.
        unsafe { execve(cat, [cat, null()].as_ptr()) };
        sair(1);
    }
    let (_, status) = wait4(QUALQUER, 0)?;
    close(leitura)?;
    close(escrita)?;
    if status.codigo() == Some(0) { Ok(()) } else { Err(Errno(0)) }
}
