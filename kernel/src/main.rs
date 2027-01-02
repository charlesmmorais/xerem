//! Xerém: um XNU em grãos.
//!
//! Grão 5: programas que criam programas, até um shell.

#![no_std] // Não há sistema operacional por baixo: nós somos o sistema.
#![no_main] // Quem chama a primeira função é o bootloader, não o Rust.

mod argumentos;
mod arquivos;
mod chamadas;
mod cpu;
mod demonstracao;
mod excecoes;
mod limine;
mod mach;
mod macho;
mod memoria;
mod mensagens;
mod nomes;
mod portas;
mod processos;
mod relogio;
mod segmentos;
mod serial;
mod tarefas;
mod terminal;
mod threads;
mod tubos;
mod unico;

use core::panic::PanicInfo;
use memoria::{PAGINA, fisica};

/// Primeira função do kernel. O Limine salta para cá.
///
/// Neste ponto a CPU já está em 64 bits, com paginação ligada, uma pilha
/// pronta e as interrupções desligadas. Não há para onde voltar: por isso `!`.
#[unsafe(no_mangle)]
extern "C" fn kmain() -> ! {
    serial::iniciar();

    if !limine::revisao_aceita() {
        panic!("o Limine não aceita a revisão pedida do protocolo de boot");
    }

    println!("Xerém {} (grão 5)", env!("CARGO_PKG_VERSION"));

    // Primeiro as exceções: se a memória der errado, queremos saber por quê.
    segmentos::iniciar();
    excecoes::iniciar();
    memoria::iniciar();

    // SAFETY: `memoria::iniciar` acabou de mapear esta pilha.
    unsafe { cpu::trocar_pilha(memoria::PILHA_TOPO.0, continuar) }
}

/// Daqui em diante, tudo é nosso: código, tabelas de páginas e pilha.
extern "C" fn continuar() -> ! {
    println!("Memória livre: {} MiB", fisica::quantas_livres() * PAGINA / (1024 * 1024));

    if cfg!(feature = "teste-estouro") {
        println!("Estourando a pilha de propósito...");
        estourar_pilha(0);
    }

    demonstracao::memoria();

    threads::iniciar();
    relogio::iniciar();
    cpu::ligar_interrupcoes();

    demonstracao::threads();
    demonstracao::programas();
    demonstracao::escassez();
    demonstracao::economia();
    if !cfg!(feature = "teste") || cfg!(feature = "teste-shell") {
        demonstracao::shell();
    }

    println!("O kernel continua de pé. CPU parada.");
    cpu::encerrar(cpu::Resultado::Sucesso)
}

/// Chama a si mesma até passar do fim da pilha.
#[inline(never)]
#[allow(unconditional_recursion)] // é o objetivo
fn estourar_pilha(profundidade: u64) -> u64 {
    let ocupa_espaco = core::hint::black_box([profundidade; 64]);
    estourar_pilha(profundidade + 1) + ocupa_espaco[0]
}

/// Chamada pelo Rust quando algo dá errado sem conserto.
#[panic_handler]
fn panico(info: &PanicInfo) -> ! {
    cpu::sem_interrupcoes(|| {
        serial::imprimir_a_forca(format_args!("PÂNICO: {info}"));
        cpu::encerrar(cpu::Resultado::Falha)
    })
}
