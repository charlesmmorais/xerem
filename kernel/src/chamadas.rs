//! Chamadas ao kernel: a única porta pela qual um programa pede algo.
//!
//! O número vai em rax. O byte alto é a classe: 1 é Mach, 2 é BSD. Os argumentos
//! vão em rdi, rsi, rdx, r10, r8 e r9.

use crate::excecoes::{Quadro, copiar_do_usuario};
use crate::memoria::Virtual;
use crate::processos::{self, Fim};
use crate::{cpu, serial};

/// Erros na numeração do BSD, que o programa recebe como `errno`.
#[derive(Clone, Copy)]
enum Erro {
    Descritor = 9,  // EBADF
    Endereco = 14,  // EFAULT
    Argumento = 22, // EINVAL
}

pub fn tratar(quadro: &mut Quadro) {
    // Daqui em diante, o relógio pode interromper a chamada como qualquer
    // outro código do kernel.
    cpu::ligar_interrupcoes();

    const CLASSE_BSD: u64 = 2;
    let (classe, numero) = (quadro.rax >> 24, quadro.rax & 0xff_ffff);
    let resposta = match (classe, numero) {
        (CLASSE_BSD, 1) => exit(quadro.rdi),
        (CLASSE_BSD, 4) => write(quadro.rdi, Virtual(quadro.rsi), quadro.rdx),
        _ => {
            const SIGSYS: u8 = 12;
            processos::encerrar_atual(Fim::Sinal(SIGSYS))
        }
    };

    // O XNU avisa um erro ligando a flag de carry, com o errno em rax.
    const CARRY: u64 = 1;
    match resposta {
        Ok(valor) => {
            quadro.rax = valor;
            quadro.rdx = 0; // segundo valor, que poucas chamadas usam
            quadro.rflags &= !CARRY;
        }
        Err(erro) => {
            quadro.rax = erro as u64;
            quadro.rflags |= CARRY;
        }
    }
}

fn exit(codigo: u64) -> ! {
    processos::encerrar_atual(Fim::Saiu(codigo as u8)) // só o byte baixo conta
}

/// Por enquanto só há um destino: a serial, como saída padrão e de erros.
fn write(descritor: u64, origem: Virtual, tamanho: u64) -> Result<u64, Erro> {
    if tamanho > i32::MAX as u64 {
        return Err(Erro::Argumento);
    }
    if !matches!(descritor as i32, 1 | 2) {
        return Err(Erro::Descritor);
    }
    // Copia aos poucos: o tamanho é o programa quem escolhe, e a pilha é nossa.
    let mut copia = [0; 256];
    let mut feito = 0;
    while feito < tamanho {
        let quantos = (tamanho - feito).min(copia.len() as u64);
        let pedaco = &mut copia[..quantos as usize];
        let de_onde = Virtual(origem.0.wrapping_add(feito));
        copiar_do_usuario(de_onde, pedaco).map_err(|_| Erro::Endereco)?;
        serial::escrever(pedaco);
        feito += quantos;
    }
    Ok(tamanho)
}
