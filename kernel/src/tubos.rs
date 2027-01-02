//! Tubos: o que um processo escreve, outro lê.
//!
//! Cada tubo é uma página usada em círculo. Quem lê um tubo vazio dorme até
//! alguém escrever; quem escreve em um cheio, até alguém ler. É isso que
//! acerta o passo de dois programas ligados por `|`.

use crate::arquivos::Erro;
use crate::memoria::{Fisico, PAGINA, fisica};
use crate::threads::{self, Evento};
use crate::unico::Unico;

const TAMANHO: usize = PAGINA as usize;

struct Dados {
    pagina: Fisico,
    /// Posição do byte mais antigo.
    inicio: usize,
    quantidade: usize,
    tem_leitor: bool,
    tem_escritor: bool,
}

const MAXIMO: usize = 16;
static TUBOS: Unico<[Option<Dados>; MAXIMO]> = Unico::novo([const { None }; MAXIMO]);

/// Um tubo, pelo número. Vale enquanto um dos lados estiver aberto.
#[derive(Clone, Copy)]
pub struct Tubo(usize);

pub struct SemLeitor;

pub fn criar() -> Result<Tubo, Erro> {
    let pagina = fisica::alocar().ok_or(Erro::SemMemoria)?;
    let tubo = TUBOS.usar(|tubos| {
        let vaga = tubos.iter().position(Option::is_none)?;
        tubos[vaga] =
            Some(Dados { pagina, inicio: 0, quantidade: 0, tem_leitor: true, tem_escritor: true });
        Some(Tubo(vaga))
    });
    if tubo.is_none() {
        // SAFETY: nenhum tubo ficou com a página.
        unsafe { fisica::liberar(pagina) };
    }
    tubo.ok_or(Erro::SistemaCheio)
}

impl Tubo {
    fn usar<R>(self, acao: impl FnOnce(&mut Dados) -> R) -> R {
        TUBOS.usar(|tubos| acao(tubos[self.0].as_mut().expect("o tubo está aberto")))
    }

    fn evento(self) -> Evento {
        Evento::Tubo(self.0)
    }

    /// Espera haver algo e lê o que couber. Zero: vazio, e ninguém mais escreve.
    pub fn ler(self, destino: &mut [u8]) -> usize {
        let mut lidos = 0;
        threads::esperar(self.evento(), || {
            self.usar(|t| {
                lidos = destino.len().min(t.quantidade);
                for byte in &mut destino[..lidos] {
                    // SAFETY: a posição está dentro da página do tubo.
                    *byte = unsafe { t.pagina.ponteiro::<u8>().add(t.inicio).read() };
                    t.inicio = (t.inicio + 1) % TAMANHO;
                }
                t.quantidade -= lidos;
                lidos > 0 || !t.tem_escritor || destino.is_empty()
            })
        });
        threads::acordar(self.evento());
        lidos
    }

    /// Escreve tudo, esperando haver espaço quantas vezes for preciso.
    pub fn escrever(self, mut origem: &[u8]) -> Result<(), SemLeitor> {
        let mut tem_leitor = true;
        while tem_leitor && !origem.is_empty() {
            threads::esperar(self.evento(), || {
                self.usar(|t| {
                    tem_leitor = t.tem_leitor;
                    let quantos = origem.len().min(TAMANHO - t.quantidade);
                    for byte in &origem[..quantos] {
                        let fim = (t.inicio + t.quantidade) % TAMANHO;
                        // SAFETY: a posição está dentro da página do tubo.
                        unsafe { t.pagina.ponteiro::<u8>().add(fim).write(*byte) };
                        t.quantidade += 1;
                    }
                    origem = &origem[quantos..];
                    quantos > 0 || !tem_leitor
                })
            });
            threads::acordar(self.evento());
        }
        if tem_leitor { Ok(()) } else { Err(SemLeitor) }
    }

    pub fn fechar_leitura(self) {
        self.fechar(|t| t.tem_leitor = false);
    }

    pub fn fechar_escrita(self) {
        self.fechar(|t| t.tem_escritor = false);
    }

    /// Fecha um lado. Quem espera do outro precisa saber que não virá mais nada.
    fn fechar(self, lado: impl FnOnce(&mut Dados)) {
        self.usar(lado);
        let acabou =
            TUBOS.usar(|tubos| tubos[self.0].take_if(|t| !t.tem_leitor && !t.tem_escritor));
        if let Some(dados) = acabou {
            // SAFETY: os dois lados fecharam, então ninguém mais usa a página.
            unsafe { fisica::liberar(dados.pagina) };
        }
        threads::acordar(self.evento());
    }
}
