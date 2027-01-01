//! A primeira porta serial do PC (COM1), nossa única saída por enquanto.
//!
//! O chip é um 16550. Ele aparece como oito portas de E/S seguidas.

use crate::cpu::{escrever_porta, ler_porta};
use core::fmt;

const COM1: u16 = 0x3f8;

const DADOS: u16 = COM1;
const INTERRUPCOES: u16 = COM1 + 1;
const FILA: u16 = COM1 + 2;
const FORMATO: u16 = COM1 + 3;
const ESTADO: u16 = COM1 + 5;

/// Bit do ESTADO que diz "pode mandar o próximo byte".
const PODE_ENVIAR: u8 = 1 << 5;

pub fn iniciar() {
    // SAFETY: COM1 tem endereço fixo no PC, e só há uma CPU rodando.
    unsafe {
        escrever_porta(INTERRUPCOES, 0x00); // vamos perguntar, não ser avisados
        escrever_porta(FORMATO, 0x80); // abre o acesso ao divisor de velocidade
        escrever_porta(DADOS, 1); // divisor 1 (byte baixo) = 115200 bits/s
        escrever_porta(INTERRUPCOES, 0); // divisor (byte alto)
        escrever_porta(FORMATO, 0x03); // fecha o acesso; 8 bits, sem paridade, 1 parada
        escrever_porta(FILA, 0x07); // liga e limpa as filas
    }
}

fn enviar(byte: u8) {
    // SAFETY: as mesmas portas de `iniciar`.
    unsafe {
        while ler_porta(ESTADO) & PODE_ENVIAR == 0 {
            core::hint::spin_loop();
        }
        escrever_porta(DADOS, byte);
    }
}

/// Com este tipo, o Rust nos dá `write!` e a formatação de graça.
pub struct Serial;

impl fmt::Write for Serial {
    fn write_str(&mut self, texto: &str) -> fmt::Result {
        for byte in texto.bytes() {
            if byte == b'\n' {
                enviar(b'\r'); // terminais seriais esperam os dois
            }
            enviar(byte);
        }
        Ok(())
    }
}

#[macro_export]
macro_rules! println {
    ($($arg:tt)*) => {{
        use core::fmt::Write;
        // Escrever na serial nunca falha; ver `write_str`.
        let _ = writeln!($crate::serial::Serial, $($arg)*);
    }};
}
