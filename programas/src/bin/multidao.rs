//! Muitos processos que partem da mesma memória e mudam só um pouco dela.
#![no_std]
#![no_main]

use core::cell::UnsafeCell;
use programas::{Argumentos, Lado, QUALQUER, close, fork, pipe, println, read, sair, wait4, write};

programas::principal!(principal);

const PAGINA: usize = 4096;
const PAGINAS: usize = 768; // 3 MiB
const FILHOS: usize = 20;

#[repr(C, align(4096))]
struct Memoria(UnsafeCell<[[u8; PAGINA]; PAGINAS]>);

// SAFETY: o programa tem uma thread só.
unsafe impl Sync for Memoria {}

static MEMORIA: Memoria = Memoria(UnsafeCell::new([[0; PAGINA]; PAGINAS]));

fn principal(_: Argumentos) -> u8 {
    // SAFETY: esta é a única referência em cada processo.
    let memoria = unsafe { &mut *MEMORIA.0.get() };
    for (i, pagina) in memoria.iter_mut().enumerate() {
        pagina.fill(i as u8);
    }

    let (leitura, escrita) = pipe().unwrap();
    for eu in 0..FILHOS {
        if let Lado::Filho = fork().unwrap() {
            close(escrita).unwrap();
            // Uma página alterada pelo programa, outra pelo kernel, a pedido.
            memoria[eu].fill(200);
            let lidos = read(leitura, &mut memoria[100 + eu][..3]).unwrap();
            let certo = memoria.iter().enumerate().all(|(i, pagina)| {
                let esperado = if i == eu { 200 } else { i as u8 };
                let pular = if i == 100 + eu { lidos } else { 0 };
                pagina[pular..].iter().all(|&b| b == esperado)
            });
            sair((!certo || memoria[100 + eu][..3] != *b"oi!") as u8);
        }
    }
    // O pai muda a memória enquanto os filhos ainda vivem.
    memoria.iter_mut().take(50).for_each(|pagina| pagina.fill(99));
    for _ in 0..FILHOS {
        write(escrita, b"oi!").unwrap();
    }
    let certos = (0..FILHOS).filter(|_| wait4(QUALQUER, 0).unwrap().1.0 == 0).count();
    println!("{certos} de {FILHOS} filhos viram a memória certa");

    let certo = memoria.iter().enumerate().all(|(i, pagina)| {
        let esperado = if i < 50 { 99 } else { i as u8 };
        pagina.iter().all(|&b| b == esperado)
    });
    println!("e o pai também: {certo}");
    0
}
