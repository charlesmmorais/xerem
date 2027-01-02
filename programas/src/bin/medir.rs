//! Roda outro programa e escreve no descritor 3 como ele terminou.
//!
//! Existe porque um shell mistura as duas coisas: nele, sair com 139 e ser
//! encerrado pelo sinal 11 dão o mesmo `$?`. O gabarito usa este programa.
#![no_std]
#![no_main]

use core::fmt::{self, Write};
use core::ptr::null;
use programas::{Argumentos, Lado, close, execve, fork, sair, wait4, write};

programas::principal!(principal);

const RELATORIO: u64 = 3;

struct Relatorio;

impl Write for Relatorio {
    fn write_str(&mut self, texto: &str) -> fmt::Result {
        write(RELATORIO, texto.as_bytes()).map(|_| ()).map_err(|_| fmt::Error)
    }
}

fn principal(argumentos: Argumentos) -> u8 {
    let Some(programa) = argumentos.iter().nth(1) else { return 2 };
    let filho = match fork() {
        Ok(Lado::Filho) => {
            _ = close(RELATORIO); // o programa não pode notar que está sendo medido
            // SAFETY: a lista termina em nulo.
            unsafe { execve(programa.as_ptr(), [programa.as_ptr(), null()].as_ptr()) };
            sair(127)
        }
        Ok(Lado::Pai(pid)) => pid,
        Err(_) => return 1,
    };
    let Ok((_, status)) = wait4(filho, 0) else { return 1 };
    let escrito = match status.sinal() {
        Some(sinal) => writeln!(Relatorio, "sinal {sinal}"),
        None => writeln!(Relatorio, "saiu {}", status.0 >> 8),
    };
    escrito.is_err() as u8
}
