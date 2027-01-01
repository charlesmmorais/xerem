//! Tabelas de páginas: como um endereço virtual vira um endereço físico.
//!
//! São quatro níveis de tabelas, cada uma com 512 entradas de 8 bytes, o que
//! dá exatamente uma página. A CPU usa 9 bits do endereço para escolher a
//! entrada em cada nível; os 12 bits que sobram são a posição na página.

use super::{Fisico, Virtual, fisica};
use crate::cpu;

const PRESENTE: u64 = 1 << 0;
const ESCRITA: u64 = 1 << 1;
const NAO_EXECUTA: u64 = 1 << 63;
/// Os bits de uma entrada que guardam o endereço da página ou da tabela.
const ENDERECO: u64 = 0x000f_ffff_ffff_f000;

/// Não existe "escrever e executar": quem pudesse gravar um código e rodá-lo
/// seria dono do kernel.
#[derive(Clone, Copy)]
pub enum Permissao {
    Leitura,
    Dados,
    Codigo,
}

impl Permissao {
    fn bits(self) -> u64 {
        match self {
            Self::Leitura => NAO_EXECUTA,
            Self::Dados => ESCRITA | NAO_EXECUTA,
            Self::Codigo => 0,
        }
    }
}

#[derive(Debug)]
pub enum Erro {
    SemMemoria,
    JaMapeado,
}

/// Um espaço de endereços. A raiz é a tabela do nível 4.
pub struct Mapa {
    raiz: Fisico,
}

impl Mapa {
    pub fn novo() -> Result<Self, Erro> {
        Ok(Self { raiz: fisica::alocar().ok_or(Erro::SemMemoria)? })
    }

    /// Faz `virtual_` levar a `fisico`. Os dois são começos de página.
    pub fn mapear(
        &mut self,
        virtual_: Virtual,
        fisico: Fisico,
        permissao: Permissao,
    ) -> Result<(), Erro> {
        let entrada = self.entrada(virtual_, true).ok_or(Erro::SemMemoria)?;
        // SAFETY: `entrada` aponta para dentro de uma tabela nossa.
        unsafe {
            if entrada.read() & PRESENTE != 0 {
                return Err(Erro::JaMapeado);
            }
            entrada.write(fisico.0 | PRESENTE | permissao.bits());
        }
        Ok(())
    }

    /// Desfaz `mapear` e devolve a página física, que continua alocada.
    pub fn desmapear(&mut self, virtual_: Virtual) -> Option<Fisico> {
        let fisico = self.traduzir(virtual_)?;
        let entrada = self.entrada(virtual_, false)?;
        // SAFETY: `entrada` aponta para dentro de uma tabela nossa.
        unsafe { entrada.write(0) };
        // A CPU guarda traduções recentes e não percebe a mudança sozinha.
        cpu::esquecer_traducao(virtual_.0);
        Some(fisico)
    }

    /// Página física para a qual `virtual_` leva, se houver.
    pub fn traduzir(&mut self, virtual_: Virtual) -> Option<Fisico> {
        let entrada = self.entrada(virtual_, false)?;
        // SAFETY: `entrada` aponta para dentro de uma tabela nossa.
        let valor = unsafe { entrada.read() };
        (valor & PRESENTE != 0).then_some(Fisico(valor & ENDERECO))
    }

    /// Desce do nível 4 ao 1 e devolve a entrada que decide sobre `virtual_`.
    /// Com `criar`, aloca as tabelas que faltarem no caminho.
    fn entrada(&mut self, virtual_: Virtual, criar: bool) -> Option<*mut u64> {
        let mut tabela = self.raiz;
        for nivel in [4, 3, 2] {
            let entrada = posicao(tabela, virtual_, nivel);
            // SAFETY: `tabela` é uma tabela deste mapa, alcançada pela janela.
            unsafe {
                if entrada.read() & PRESENTE == 0 {
                    if !criar {
                        return None;
                    }
                    // A página vem zerada, ou seja, com 512 entradas ausentes.
                    // Aqui liberamos a escrita; quem restringe é o nível 1.
                    entrada.write(fisica::alocar()?.0 | PRESENTE | ESCRITA);
                }
                tabela = Fisico(entrada.read() & ENDERECO);
            }
        }
        Some(posicao(tabela, virtual_, 1))
    }

    /// Passa a usar este mapa.
    ///
    /// # Safety
    /// O mapa precisa conter o código em execução, a pilha e todo dado em uso.
    pub unsafe fn ativar(&self) {
        // SAFETY: garantido por quem chama.
        unsafe { cpu::usar_tabelas(self.raiz.0) };
    }
}

/// Endereço da entrada de `tabela` que `virtual_` escolhe naquele nível.
fn posicao(tabela: Fisico, virtual_: Virtual, nivel: u32) -> *mut u64 {
    let indice = (virtual_.0 >> (12 + 9 * (nivel - 1))) & 0x1ff;
    Fisico(tabela.0 + indice * 8).ponteiro()
}
