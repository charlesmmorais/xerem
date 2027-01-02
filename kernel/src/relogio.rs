//! O relógio: uma interrupção a cada 10 ms.
//!
//! Cada CPU tem um temporizador próprio, no APIC local. Ele é bom de usar, mas
//! ninguém diz a que velocidade conta. Medimos isso com o temporizador antigo
//! do PC (o PIT), que é lento e ruim de usar, mas tem velocidade conhecida.

use crate::cpu::{self, escrever_porta, ler_porta};
use crate::memoria::{self, Fisico, Virtual};
use crate::{terminal, threads};
use core::sync::atomic::{AtomicU64, Ordering};

/// Exceção que escolhemos para o relógio. As 32 primeiras são da própria CPU.
pub const INTERRUPCAO: u64 = 32;
/// O APIC usa esta quando desiste de uma interrupção. Não pede resposta.
pub const INTERRUPCAO_FALSA: u64 = 47;

const TIQUES_POR_SEGUNDO: u32 = 100;

static TIQUES: AtomicU64 = AtomicU64::new(0);

/// Registradores do APIC local, em bytes a partir do começo dele.
mod apic {
    pub const FIM_DA_INTERRUPCAO: u64 = 0x0b0;
    pub const LIGAR: u64 = 0x0f0;
    pub const TEMPORIZADOR: u64 = 0x320;
    pub const CONTAGEM_INICIAL: u64 = 0x380;
    pub const CONTAGEM_ATUAL: u64 = 0x390;
    pub const DIVISOR: u64 = 0x3e0;
}

fn escrever(registrador: u64, valor: u32) {
    // SAFETY: `iniciar` mapeou a página do APIC neste endereço.
    unsafe { ((memoria::APIC.0 + registrador) as *mut u32).write_volatile(valor) }
}

fn ler(registrador: u64) -> u32 {
    // SAFETY: a mesma página de `escrever`.
    unsafe { ((memoria::APIC.0 + registrador) as *const u32).read_volatile() }
}

pub fn iniciar() {
    let base = cpu::base_do_apic().expect("este kernel só sabe usar o APIC pela memória");
    memoria::mapear_dispositivo(Virtual(memoria::APIC.0), Fisico(base));

    const LIGADO: u32 = 1 << 8;
    const DIVIDIR_POR_16: u32 = 0b0011;
    const REPETIR: u32 = 1 << 17;
    escrever(apic::LIGAR, LIGADO | INTERRUPCAO_FALSA as u32);
    escrever(apic::DIVISOR, DIVIDIR_POR_16);

    // Quanto o APIC conta enquanto o PIT marca um tique? O temporizador do APIC
    // ainda está mascarado, então esta contagem não interrompe ninguém.
    let inicio = u32::MAX;
    esperar_um_tique_no_pit(|| escrever(apic::CONTAGEM_INICIAL, inicio));
    let contagem = inicio - ler(apic::CONTAGEM_ATUAL);

    escrever(apic::TEMPORIZADOR, REPETIR | INTERRUPCAO as u32);
    escrever(apic::CONTAGEM_INICIAL, contagem);
}

/// Espera um tique no canal 2 do PIT, que não gera interrupção.
/// Chama `ao_comecar` no instante em que a contagem começa.
fn esperar_um_tique_no_pit(ao_comecar: impl FnOnce()) {
    const FREQUENCIA: u32 = 1_193_182; // Hz, a mesma desde o primeiro PC
    const CANAL_2: u16 = 0x42;
    const COMANDO: u16 = 0x43;
    const CONTROLE: u16 = 0x61;
    const TERMINOU: u8 = 1 << 5;

    let [baixo, alto, ..] = (FREQUENCIA / TIQUES_POR_SEGUNDO).to_le_bytes();
    // SAFETY: portas fixas do PC. O canal 2 só servia ao alto-falante.
    unsafe {
        escrever_porta(CONTROLE, ler_porta(CONTROLE) & !0b10 | 0b01); // conta, sem som
        escrever_porta(COMANDO, 0b1011_0000); // canal 2, conta uma vez até zero
        escrever_porta(CANAL_2, baixo);
        escrever_porta(CANAL_2, alto); // começa aqui
        ao_comecar();
        while ler_porta(CONTROLE) & TERMINOU == 0 {
            core::hint::spin_loop();
        }
    }
}

/// Quantos tiques se passaram desde que o relógio foi ligado.
pub fn agora() -> u64 {
    TIQUES.load(Ordering::Relaxed)
}

/// O primeiro tique em que já terão passado `ms` milissegundos.
pub fn daqui_a(ms: u32) -> u64 {
    if ms == 0 {
        return agora();
    }
    // Um tique a mais, porque o atual já pode estar no fim.
    agora() + (ms as u64 * TIQUES_POR_SEGUNDO as u64).div_ceil(1000) + 1
}

/// Chamada a cada interrupção do relógio, com as interrupções desligadas.
pub fn tique() {
    let agora = TIQUES.fetch_add(1, Ordering::Relaxed) + 1;
    // Avisa o APIC antes de trocar de thread. Se deixássemos para depois,
    // ele seguraria os próximos tiques até esta thread voltar a rodar.
    escrever(apic::FIM_DA_INTERRUPCAO, 0);
    terminal::recolher();
    threads::acordar(threads::Evento::Hora(agora));
    threads::escalonar();
}
