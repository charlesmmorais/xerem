//! Xerém: um XNU em grãos.
//!
//! Grão 1: o kernel assume a máquina e escreve na porta serial.

#![no_std] // Não há sistema operacional por baixo: nós somos o sistema.
#![no_main] // Quem chama a primeira função é o bootloader, não o Rust.

mod cpu;
mod limine;
mod serial;

use core::panic::PanicInfo;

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

    println!("Xerém {} (grão 1)", env!("CARGO_PKG_VERSION"));
    println!("Alvo de compatibilidade: xnu-12377.121.6, x86_64");
    println!("Nada mais a fazer. CPU parada.");

    cpu::encerrar(cpu::Resultado::Sucesso)
}

/// Chamada pelo Rust quando algo dá errado sem conserto.
#[panic_handler]
fn panico(info: &PanicInfo) -> ! {
    println!("PÂNICO: {info}");
    cpu::encerrar(cpu::Resultado::Falha)
}
