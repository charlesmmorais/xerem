//! GDT e TSS: o pouco que resta da segmentação em 64 bits.
//!
//! Elas dizem à CPU o que é código de kernel e o que é de usuário, e em que
//! pilha entrar quando um programa é interrompido.

use crate::memoria::Virtual;
use crate::unico::Unico;
use core::arch::asm;
use core::mem::size_of;
use core::sync::atomic::{AtomicU64, Ordering};

// A ordem não é livre: a instrução `syscall` supõe que os dados do kernel vêm
// logo depois do código. Os de usuário têm os mesmos valores que no XNU, e os
// dois bits de baixo são o privilégio (3 = o menor).
pub const CODIGO: u16 = 0x08;
const TSS: u16 = 0x30;
pub const DADOS_DO_USUARIO: u16 = 0x20 | 3;
pub const CODIGO_DO_USUARIO: u16 = 0x28 | 3;

/// Número da pilha de emergência dentro da TSS (a CPU conta a partir de 1).
pub const PILHA_DE_EMERGENCIA: u8 = 1;

const TAMANHO_DA_PILHA: usize = 16 * 1024;

#[repr(C, align(16))]
struct Pilha([u8; TAMANHO_DA_PILHA]);

static EMERGENCIA: Unico<Pilha> = Unico::novo(Pilha([0; TAMANHO_DA_PILHA]));

/// Formato fixado pela CPU. Em 64 bits, serve só para guardar pilhas.
#[repr(C, packed(4))]
struct EstadoDaTarefa {
    reservado_0: u32,
    pilhas_por_privilegio: [u64; 3],
    reservado_1: u64,
    pilhas_de_interrupcao: [u64; 7],
    reservado_2: [u16; 5],
    mapa_de_portas: u16,
}

static ESTADO: Unico<EstadoDaTarefa> = Unico::novo(EstadoDaTarefa {
    reservado_0: 0,
    pilhas_por_privilegio: [0; 3],
    reservado_1: 0,
    pilhas_de_interrupcao: [0; 7],
    reservado_2: [0; 5],
    mapa_de_portas: size_of::<EstadoDaTarefa>() as u16, // fora do limite = não há mapa
});

const ENTRADAS: usize = 8;

static TABELA: Unico<[u64; ENTRADAS]> = Unico::novo([
    0,                     // a CPU exige que a primeira seja nula
    0x00af_9b00_0000_ffff, // código de kernel, 64 bits
    0x00cf_9300_0000_ffff, // dados de kernel
    0,                     // no XNU, código de usuário de 32 bits
    0x00cf_f300_0000_ffff, // dados de usuário
    0x00af_fb00_0000_ffff, // código de usuário, 64 bits
    0,                     // TSS: ocupa duas entradas, preenchidas em `iniciar`
    0,
]);

/// Pilha em que `syscall` entra no kernel. A instrução não troca de pilha
/// sozinha, ao contrário das interrupções, que consultam a TSS.
pub static PILHA_DAS_CHAMADAS: AtomicU64 = AtomicU64::new(0);

/// Define em que pilha o kernel entra quando o programa atual for interrompido
/// ou pedir algo. Muda a cada troca de thread.
pub fn entrar_por(topo: Virtual) {
    ESTADO.usar(|e| e.pilhas_por_privilegio[0] = topo.0);
    PILHA_DAS_CHAMADAS.store(topo.0, Ordering::Relaxed);
}

pub fn iniciar() {
    let topo = EMERGENCIA.usar(|p| &raw mut *p as u64) + TAMANHO_DA_PILHA as u64;
    let estado = ESTADO.usar(|e| {
        e.pilhas_de_interrupcao[PILHA_DE_EMERGENCIA as usize - 1] = topo;
        &raw const *e as u64
    });

    let tabela = TABELA.usar(|t| {
        // O endereço da TSS vai picado em quatro pedaços, herança de 1982.
        let limite = size_of::<EstadoDaTarefa>() as u64 - 1;
        t[TSS as usize / 8] = limite
            | (estado & 0x00ff_ffff) << 16
            | 0x89 << 40 // presente, do tipo TSS
            | (estado >> 24 & 0xff) << 56;
        t[TSS as usize / 8 + 1] = estado >> 32;
        &raw const *t as u64
    });

    let registro = crate::cpu::RegistroDeTabela::novo(size_of::<[u64; ENTRADAS]>(), tabela);
    // SAFETY: a tabela é global e está completa. O `retfq` é o jeito de trocar
    // `cs`: ele tira da pilha o novo endereço e o novo segmento.
    unsafe {
        asm!(
            "lgdt [{registro}]",
            "push {codigo}",
            "lea {tmp}, [rip + 2f]",
            "push {tmp}",
            "retfq",
            "2:",
            "mov ds, {nulo:x}",
            "mov es, {nulo:x}",
            "mov ss, {nulo:x}",
            "ltr {tss:x}",
            registro = in(reg) &registro,
            codigo = const CODIGO,
            tmp = lateout(reg) _,
            nulo = in(reg) 0,
            tss = in(reg) TSS,
        );
    }
}
