//! Chega a todos os limites do sistema e confere que ele se recupera.
//!
//! Os limites mudam de um kernel para outro, então não os escrevemos: o que
//! precisa ser igual é continuar tudo funcionando depois.
#![no_std]
#![no_main]

use programas::mach::{direito::RECEBER, port_allocate, port_mod_refs};
use programas::{Argumentos, Errno, Lado, QUALQUER, close, fork, pipe, println, read, sair, wait4};

programas::principal!(principal);

const MUITOS: usize = 40;

fn principal(_: Argumentos) -> u8 {
    let primeira = encher_de_tubos();
    println!("tubos: o mesmo limite duas vezes: {}", primeira == encher_de_tubos());

    // Filhos que dormem até fecharmos o tubo, tantos quantos o kernel deixar.
    let primeira = encher_de_filhos(|| {});
    println!("filhos: todos recolhidos, duas vezes: {}", primeira == encher_de_filhos(|| {}));

    // Cada filho abre quantos tubos conseguir. Juntos, eles disputam o limite
    // do sistema, e não só o de cada um.
    encher_de_filhos(|| while pipe().is_ok() {});
    println!("depois da disputa: {}", primeira == encher_de_filhos(|| {}));
    println!("tubos de novo: {:?}", pipe());

    let primeira = encher_de_portas();
    println!("portas: o mesmo limite duas vezes: {}", primeira == encher_de_portas());
    encher_de_filhos(|| _ = encher_de_portas());
    println!("depois da disputa: {}", primeira == encher_de_portas());
    0
}

/// Abre tubos até o kernel recusar, fecha tudo e diz quantos foram.
fn encher_de_tubos() -> usize {
    let mut abertos = 0;
    while let Ok((_, escrita)) = pipe() {
        abertos = abertos.max(escrita);
    }
    (3..=abertos).for_each(|fd| _ = close(fd));
    abertos as usize
}

/// Cria portas, até um número que todo kernel deveria aguentar, e as encerra.
fn encher_de_portas() -> usize {
    let mut portas = [0; 400];
    let mut criadas = 0;
    while criadas < portas.len()
        && let Ok(porta) = port_allocate(RECEBER)
    {
        portas[criadas] = porta;
        criadas += 1;
    }
    portas[..criadas].iter().for_each(|&porta| _ = port_mod_refs(porta, RECEBER, -1));
    criadas
}

/// Cria filhos até `MUITOS` ou até o kernel recusar. Devolve quantos foram, e
/// entra em pânico se algum se perder.
fn encher_de_filhos(tarefa: impl Fn()) -> usize {
    let (leitura, escrita) = pipe().unwrap();
    let mut criados = 0;
    while criados < MUITOS {
        match fork() {
            Ok(Lado::Filho) => {
                _ = close(escrita);
                tarefa();
                _ = read(leitura, &mut [0]);
                sair(0);
            }
            Ok(Lado::Pai(_)) => criados += 1,
            Err(Errno(_)) => break,
        }
    }
    close(escrita).unwrap();
    close(leitura).unwrap();
    for _ in 0..criados {
        assert_eq!(wait4(QUALQUER, 0).unwrap().1.0, 0);
    }
    assert!(wait4(QUALQUER, 0).is_err());
    criados
}
