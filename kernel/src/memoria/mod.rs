//! Memória: quem é dono de cada página e por qual endereço a alcançamos.
//!
//! `fisica` cuida das páginas de RAM. `tabelas` decide que endereço virtual
//! leva a qual página. Este arquivo junta os dois e monta o mapa do kernel.

pub mod fisica;
pub mod tabelas;

use crate::limine::{self, Regiao};
use crate::unico::Unico;
use core::sync::atomic::{AtomicU64, Ordering};
use tabelas::{Mapa, Permissao};

pub const PAGINA: u64 = 4096;

/// Topo da pilha do kernel, longe do resto dele (ver `linker.ld`).
pub const PILHA_TOPO: Virtual = Virtual(0xffff_ffff_c000_0000);
const PILHA_PAGINAS: u64 = 16;

/// Endereço na memória física. Não dá para usá-lo direto: a CPU só fala virtual.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Fisico(pub u64);

/// Endereço como a CPU o vê, antes de passar pelas tabelas de páginas.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Virtual(pub u64);

static DESLOCAMENTO: AtomicU64 = AtomicU64::new(0);

impl Fisico {
    /// Por onde o kernel alcança este endereço: a janela que mostra toda a RAM.
    pub fn na_janela(self) -> Virtual {
        Virtual(self.0 + DESLOCAMENTO.load(Ordering::Relaxed))
    }

    pub fn ponteiro<T>(self) -> *mut T {
        self.na_janela().0 as *mut T
    }
}

pub static MAPA_DO_KERNEL: Unico<Option<Mapa>> = Unico::novo(None);

// Marcas do linker.ld. Só o endereço delas importa; não há nada para ler.
unsafe extern "C" {
    static codigo_inicio: u8;
    static codigo_fim: u8;
    static constantes_inicio: u8;
    static constantes_fim: u8;
    static dados_inicio: u8;
    static dados_fim: u8;
}

/// Assume a memória: conta as páginas livres e troca as tabelas do Limine
/// pelas nossas.
pub fn iniciar() {
    DESLOCAMENTO.store(limine::deslocamento_fisico(), Ordering::Relaxed);
    fisica::iniciar();

    let mapa = montar_mapa_do_kernel().expect("falta memória para as tabelas de páginas");
    // SAFETY: o mapa novo contém o código em execução, os dados, a pilha atual
    // (em memória do bootloader, que está na janela) e a janela física.
    unsafe { mapa.ativar() };
    MAPA_DO_KERNEL.usar(|m| *m = Some(mapa));
}

fn montar_mapa_do_kernel() -> Result<Mapa, tabelas::Erro> {
    let mut mapa = Mapa::novo()?;

    // 1. A janela física. O trecho onde está o kernel fica de fora: por aqui
    //    ele apareceria como dado comum, e seria possível escrever no código.
    for regiao in limine::regioes() {
        if regiao.tipo == Regiao::LIVRE || regiao.tipo == Regiao::DO_BOOTLOADER {
            for base in paginas(regiao.base, regiao.base + regiao.tamanho) {
                let fisico = Fisico(base);
                mapa.mapear(fisico.na_janela(), fisico, Permissao::Dados)?;
            }
        }
    }

    // 2. O próprio kernel, cada parte só com o que precisa.
    let deslocamento = limine::deslocamento_do_kernel();
    let partes = [
        (&raw const codigo_inicio, &raw const codigo_fim, Permissao::Codigo),
        (&raw const constantes_inicio, &raw const constantes_fim, Permissao::Leitura),
        (&raw const dados_inicio, &raw const dados_fim, Permissao::Dados),
    ];
    for (inicio, fim, permissao) in partes {
        for base in paginas(inicio as u64, fim as u64) {
            mapa.mapear(Virtual(base), Fisico(base - deslocamento), permissao)?;
        }
    }

    // 3. Uma pilha nossa. A página logo abaixo dela fica sem mapear, de
    //    propósito: se a pilha estourar, a CPU avisa em vez de estragar dados.
    for base in paginas(PILHA_TOPO.0 - PILHA_PAGINAS * PAGINA, PILHA_TOPO.0) {
        let pagina = fisica::alocar().ok_or(tabelas::Erro::SemMemoria)?;
        mapa.mapear(Virtual(base), pagina, Permissao::Dados)?;
    }

    Ok(mapa)
}

/// Endereço de cada página entre `inicio` e `fim`.
fn paginas(inicio: u64, fim: u64) -> impl Iterator<Item = u64> {
    (inicio..fim).step_by(PAGINA as usize)
}
