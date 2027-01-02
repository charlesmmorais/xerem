//! O terminal: o que se digita na serial, uma linha de cada vez.
//!
//! Os programas só recebem uma linha depois do Enter. Até lá ela fica aqui, e
//! dá para corrigi-la. É o kernel que mostra na tela o que foi digitado.

use crate::serial;
use crate::threads::{self, Evento};
use crate::unico::Unico;

struct Terminal {
    /// Primeiro as linhas completas que ninguém leu, depois a que está em uso.
    dados: [u8; 1024],
    prontos: usize,
    usados: usize,
    /// Ctrl+D em uma linha vazia: a próxima leitura diz que a entrada acabou.
    acabou: bool,
}

static TERMINAL: Unico<Terminal> =
    Unico::novo(Terminal { dados: [0; 1024], prontos: 0, usados: 0, acabou: false });

/// Recolhe o que chegou pela serial. Chamada a cada tique do relógio: é mais
/// simples do que uma interrupção própria, e ninguém digita rápido o bastante
/// para notar.
pub fn recolher() {
    while let Some(byte) = serial::receber() {
        TERMINAL.usar(|t| t.digitar(byte));
    }
}

impl Terminal {
    fn digitar(&mut self, byte: u8) {
        const CTRL_D: u8 = 4;
        const APAGAR: [u8; 2] = [0x08, 0x7f];
        match byte {
            b'\r' | b'\n' => {
                if self.guardar(b'\n') {
                    self.entregar();
                }
            }
            CTRL_D => {
                self.acabou |= self.usados == self.prontos;
                self.entregar();
            }
            _ if APAGAR.contains(&byte) => self.apagar(),
            // A última posição fica para o Enter. Sem ela, uma linha comprida
            // demais nunca terminaria.
            _ if self.usados + 1 < self.dados.len() && byte >= b' ' => _ = self.guardar(byte),
            _ => {}
        }
    }

    fn guardar(&mut self, byte: u8) -> bool {
        let cabe = self.usados < self.dados.len();
        if cabe {
            self.dados[self.usados] = byte;
            self.usados += 1;
            serial::escrever(&[byte]);
        }
        cabe
    }

    fn entregar(&mut self) {
        self.prontos = self.usados;
        threads::acordar(Evento::Teclado);
    }

    /// Apaga a última letra, que em UTF-8 pode ocupar mais de um byte.
    fn apagar(&mut self) {
        let eh_continuacao = |byte: u8| byte & 0xc0 == 0x80;
        while self.usados > self.prontos {
            self.usados -= 1;
            if !eh_continuacao(self.dados[self.usados]) {
                serial::escrever(b"\x08 \x08"); // volta, cobre com espaço, volta
                break;
            }
        }
    }
}

/// Espera haver uma linha e entrega o que couber dela. Zero: a entrada acabou.
pub fn ler(destino: &mut [u8]) -> usize {
    let mut lidos = 0;
    threads::esperar(Evento::Teclado, || {
        TERMINAL.usar(|t| {
            let linha = t.dados[..t.prontos].iter().position(|&b| b == b'\n');
            lidos = linha.map_or(t.prontos, |fim| fim + 1).min(destino.len());
            destino[..lidos].copy_from_slice(&t.dados[..lidos]);
            t.dados.copy_within(lidos..t.usados, 0);
            t.prontos -= lidos;
            t.usados -= lidos;
            let acabou = lidos == 0 && core::mem::take(&mut t.acabou);
            lidos > 0 || acabou || destino.is_empty()
        })
    });
    lidos
}
