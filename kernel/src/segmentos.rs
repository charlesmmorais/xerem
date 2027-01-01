//! GDT e TSS: o pouco que resta da segmentação em 64 bits.
//!
//! Só precisamos delas para duas coisas: dizer à CPU que o código é de kernel
//! e de 64 bits, e dar a ela uma pilha de emergência.

use crate::unico::Unico;
use core::arch::asm;
use core::mem::size_of;

pub const CODIGO: u16 = 0x08;
const TSS: u16 = 0x10;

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

static TABELA: Unico<[u64; 4]> = Unico::novo([
    0,                     // a CPU exige que a primeira seja nula
    0x00af_9b00_0000_ffff, // código de kernel, 64 bits
    0,                     // TSS: ocupa duas entradas, preenchidas em `iniciar`
    0,
]);

pub fn iniciar() {
    let topo = EMERGENCIA.usar(|p| &raw mut *p as u64) + TAMANHO_DA_PILHA as u64;
    let estado = ESTADO.usar(|e| {
        e.pilhas_de_interrupcao[PILHA_DE_EMERGENCIA as usize - 1] = topo;
        &raw const *e as u64
    });

    let tabela = TABELA.usar(|t| {
        // O endereço da TSS vai picado em quatro pedaços, herança de 1982.
        let limite = size_of::<EstadoDaTarefa>() as u64 - 1;
        t[2] = limite
            | (estado & 0x00ff_ffff) << 16
            | 0x89 << 40 // presente, do tipo TSS
            | (estado >> 24 & 0xff) << 56;
        t[3] = estado >> 32;
        &raw const *t as u64
    });

    let registro = crate::cpu::RegistroDeTabela::novo(size_of::<[u64; 4]>(), tabela);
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
