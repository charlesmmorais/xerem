//! Memória: quem é dono de cada página e por qual endereço a alcançamos.
//!
//! `fisica` cuida das páginas de RAM. `tabelas` decide que endereço virtual
//! leva a qual página. Este arquivo junta os dois e monta o mapa do kernel.

pub mod caixa;
pub mod fisica;
pub mod tabelas;

use crate::cpu;
use crate::limine::{self, Regiao};
use crate::unico::Unico;
use core::sync::atomic::{AtomicU64, Ordering};
use tabelas::{Mapa, Permissao};

pub const PAGINA: u64 = 4096;

/// Onde acaba a parte dos programas no espaço de endereços, como no XNU.
pub const LIMITE_DO_USUARIO: u64 = 0x0000_7fff_ffff_f000;

/// Topo da pilha do kernel, longe do resto dele (ver `linker.ld`).
pub const PILHA_TOPO: Virtual = Virtual(0xffff_ffff_c000_0000);
const PILHA_PAGINAS: u64 = 16;

/// Pilhas das outras threads, logo acima. Cada uma ocupa a metade de cima do
/// seu espaço; a de baixo fica sem mapear e serve de guarda.
pub const PILHAS_DE_THREADS: usize = 32;
const PILHA_DE_THREAD_PAGINAS: u64 = 4;
const ESPACO_POR_PILHA: u64 = 2 * PILHA_DE_THREAD_PAGINAS * PAGINA;

/// Onde mapeamos os registradores do APIC local (ver `relogio.rs`).
pub const APIC: Virtual = Virtual(0xffff_ffff_e000_0000);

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
    cpu::ligar_protecoes();
    // SAFETY: o mapa novo contém o código em execução, os dados, a pilha atual
    // (em memória do bootloader, que está na janela) e a janela física.
    unsafe { cpu::trocar_mapa(mapa.raiz().0) };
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

    //    Os arquivos que o Limine carregou ficam no mesmo tipo de trecho que o
    //    kernel, então entram à parte, e só para leitura.
    for arquivo in limine::arquivos() {
        let inicio = arquivo.conteudo.as_ptr() as u64;
        for base in paginas(inicio, inicio + arquivo.conteudo.len() as u64) {
            let fisico = Fisico(base - DESLOCAMENTO.load(Ordering::Relaxed));
            mapa.mapear(Virtual(base), fisico, Permissao::Leitura)?;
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

pub fn raiz_do_kernel() -> Fisico {
    MAPA_DO_KERNEL.usar(|mapa| mapa.as_ref().expect("o mapa do kernel já existe").raiz())
}

/// Torna os registradores de um dispositivo visíveis em `virtual_`.
pub fn mapear_dispositivo(virtual_: Virtual, fisico: Fisico) {
    MAPA_DO_KERNEL.usar(|mapa| {
        let mapa = mapa.as_mut().expect("o mapa do kernel já existe");
        mapa.mapear(virtual_, fisico, Permissao::Dispositivo).expect("o endereço é reservado");
    });
}

fn paginas_da_pilha(numero: usize) -> impl Iterator<Item = u64> {
    let topo = PILHA_TOPO.0 + (numero as u64 + 1) * ESPACO_POR_PILHA;
    paginas(topo - PILHA_DE_THREAD_PAGINAS * PAGINA, topo)
}

/// Mapeia a pilha da thread `numero` e devolve o topo dela.
pub fn alocar_pilha(numero: usize) -> Result<Virtual, tabelas::Erro> {
    MAPA_DO_KERNEL.usar(|mapa| {
        let mapa = mapa.as_mut().expect("o mapa do kernel já existe");
        for base in paginas_da_pilha(numero) {
            let resultado = fisica::alocar().ok_or(tabelas::Erro::SemMemoria).and_then(|pagina| {
                mapa.mapear(Virtual(base), pagina, Permissao::Dados).inspect_err(|_| {
                    // SAFETY: a página não chegou a ser mapeada, então é só nossa.
                    unsafe { fisica::liberar(pagina) };
                })
            });
            if let Err(erro) = resultado {
                desfazer_pilha(mapa, numero);
                return Err(erro);
            }
        }
        Ok(Virtual(PILHA_TOPO.0 + (numero as u64 + 1) * ESPACO_POR_PILHA))
    })
}

/// Desfaz `alocar_pilha`. A thread já precisa ter terminado.
pub fn liberar_pilha(numero: usize) {
    MAPA_DO_KERNEL.usar(|mapa| {
        desfazer_pilha(mapa.as_mut().expect("o mapa do kernel já existe"), numero);
    });
}

/// Devolve as páginas que a pilha tiver, mesmo que não sejam todas.
fn desfazer_pilha(mapa: &mut Mapa, numero: usize) {
    for pagina in paginas_da_pilha(numero).filter_map(|base| mapa.desmapear(Virtual(base))) {
        // SAFETY: ninguém usa a pilha, e a página não está mais mapeada.
        unsafe { fisica::liberar(pagina) };
    }
}

/// Endereço de cada página entre `inicio` e `fim`.
pub fn paginas(inicio: u64, fim: u64) -> impl Iterator<Item = u64> {
    (inicio..fim).step_by(PAGINA as usize)
}
