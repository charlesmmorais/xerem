//! As poucas instruções que o Rust não oferece como linguagem.

use core::arch::asm;

/// Escreve um byte em uma porta de E/S.
///
/// # Safety
/// Portas controlam o hardware. Quem chama garante que a porta é a certa.
pub unsafe fn escrever_porta(porta: u16, valor: u8) {
    // SAFETY: garantido por quem chama.
    unsafe {
        asm!("out dx, al", in("dx") porta, in("al") valor,
             options(nomem, nostack, preserves_flags));
    }
}

/// Lê um byte de uma porta de E/S.
///
/// # Safety
/// Ler pode mudar o estado do dispositivo. Quem chama garante a porta.
pub unsafe fn ler_porta(porta: u16) -> u8 {
    let valor: u8;
    // SAFETY: garantido por quem chama.
    unsafe {
        asm!("in al, dx", in("dx") porta, out("al") valor,
             options(nomem, nostack, preserves_flags));
    }
    valor
}

/// Para a CPU de vez.
fn parar() -> ! {
    loop {
        // SAFETY: desligar interrupções e dormir não toca na memória.
        unsafe { asm!("cli", "hlt", options(nomem, nostack)) };
    }
}

#[derive(Clone, Copy)]
pub enum Resultado {
    Sucesso = 0x10,
    Falha = 0x11,
}

/// Fim do kernel. Nos testes, avisa o QEMU do resultado antes de parar.
pub fn encerrar(resultado: Resultado) -> ! {
    if cfg!(feature = "teste") {
        // SAFETY: 0xf4 é a porta do `isa-debug-exit`, que o script de teste liga.
        unsafe { escrever_porta(0xf4, resultado as u8) };
    }
    parar()
}
