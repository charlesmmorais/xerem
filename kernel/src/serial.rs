//! A primeira porta serial do PC (COM1), nossa única saída por enquanto.
//!
//! O chip é um 16550. Ele aparece como oito portas de E/S seguidas.

use crate::cpu::{escrever_porta, ler_porta};
use crate::unico::Unico;
use core::fmt::{self, Write};

const COM1: u16 = 0x3f8;

const DADOS: u16 = COM1;
const INTERRUPCOES: u16 = COM1 + 1;
const FILA: u16 = COM1 + 2;
const FORMATO: u16 = COM1 + 3;
const ESTADO: u16 = COM1 + 5;

/// Bit do ESTADO que diz "chegou um byte".
const CHEGOU: u8 = 1 << 0;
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

/// O próximo byte recebido, se houver.
pub fn receber() -> Option<u8> {
    // SAFETY: as mesmas portas de `iniciar`.
    unsafe {
        let estado = ler_porta(ESTADO);
        // Sem nenhum chip ali, a leitura devolve tudo ligado.
        (estado != 0xff && estado & CHEGOU != 0).then(|| ler_porta(DADOS))
    }
}

fn enviar_de_terminal(byte: u8) {
    if byte == b'\n' {
        enviar(b'\r'); // terminais seriais esperam os dois
    }
    enviar(byte);
}

/// Com este tipo, o Rust nos dá `write!` e a formatação de graça.
struct Serial;

impl Write for Serial {
    fn write_str(&mut self, texto: &str) -> fmt::Result {
        texto.bytes().for_each(enviar_de_terminal);
        Ok(())
    }
}

static SERIAL: Unico<Serial> = Unico::novo(Serial);

/// Escreve uma linha inteira, sem que outra thread se meta no meio.
pub fn imprimir(linha: fmt::Arguments) {
    // Escrever na serial nunca falha; ver `write_str`.
    SERIAL.usar(|serial| _ = writeln!(serial, "{linha}"));
}

/// Escreve bytes como vieram, sejam ou não texto.
pub fn escrever(bytes: &[u8]) {
    SERIAL.usar(|_| bytes.iter().for_each(|&byte| enviar_de_terminal(byte)));
}

/// Para o pânico: escreve mesmo que a serial esteja em uso, porque quem a
/// usava não vai continuar.
pub fn imprimir_a_forca(linha: fmt::Arguments) {
    _ = writeln!(Serial, "{linha}");
}

#[macro_export]
macro_rules! println {
    ($($arg:tt)*) => { $crate::serial::imprimir(format_args!($($arg)*)) };
}
