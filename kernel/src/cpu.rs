//! As poucas instruções que o Rust não oferece como linguagem.

use crate::segmentos;
use core::arch::asm;

/// Escreve um byte em uma porta de E/S.
///
/// # Safety
/// Portas controlam o hardware. Quem chama garante que a porta é a certa.
pub unsafe fn escrever_porta(porta: u16, valor: u8) {
    // SAFETY: garantido por quem chama.
    unsafe {
        asm!("out dx, al", in("dx") porta, in("al") valor,
             options(nomem, nostack, preserves_flags));
    }
}

/// Lê um byte de uma porta de E/S.
///
/// # Safety
/// Ler pode mudar o estado do dispositivo. Quem chama garante a porta.
pub unsafe fn ler_porta(porta: u16) -> u8 {
    let valor: u8;
    // SAFETY: garantido por quem chama.
    unsafe {
        asm!("in al, dx", in("dx") porta, out("al") valor,
             options(nomem, nostack, preserves_flags));
    }
    valor
}

/// O formato que `lgdt` e `lidt` esperam: tamanho menos um e endereço.
#[repr(C, packed)]
pub struct RegistroDeTabela {
    limite: u16,
    endereco: u64,
}

impl RegistroDeTabela {
    pub fn novo(tamanho: usize, endereco: u64) -> Self {
        Self { limite: tamanho as u16 - 1, endereco }
    }
}

/// Diz à CPU onde está a tabela de exceções.
///
/// # Safety
/// A tabela precisa existir para sempre e ter só entradas válidas.
pub unsafe fn usar_excecoes(registro: &RegistroDeTabela) {
    // SAFETY: garantido por quem chama.
    unsafe { asm!("lidt [{}]", in(reg) registro, options(readonly, nostack, preserves_flags)) };
}

/// Registradores de configuração da CPU, lidos e escritos por número.
mod msr {
    pub const APIC_BASE: u32 = 0x1b;
    pub const EFER: u32 = 0xc000_0080;
    pub const STAR: u32 = 0xc000_0081;
    pub const LSTAR: u32 = 0xc000_0082;
    pub const SFMASK: u32 = 0xc000_0084;
}

fn ler_msr(numero: u32) -> u64 {
    let (baixo, alto): (u32, u32);
    // SAFETY: só lê, e todos os números acima existem em CPUs de 64 bits.
    unsafe {
        asm!("rdmsr", in("ecx") numero, out("eax") baixo, out("edx") alto,
             options(nomem, nostack, preserves_flags));
    }
    (alto as u64) << 32 | baixo as u64
}

/// # Safety
/// Estes registradores mudam como a CPU funciona. Quem chama garante o valor.
unsafe fn escrever_msr(numero: u32, valor: u64) {
    // SAFETY: garantido por quem chama.
    unsafe {
        asm!("wrmsr", in("ecx") numero, in("eax") valor as u32, in("edx") (valor >> 32) as u32,
             options(nostack, preserves_flags));
    }
}

/// Liga as duas proteções de que as nossas tabelas de páginas dependem.
pub fn ligar_protecoes() {
    const PERMITE_NAO_EXECUTAR: u64 = 1 << 11;
    const PROTEGE_ATE_DO_KERNEL: u64 = 1 << 16;
    // SAFETY: só torna a CPU mais rigorosa; o kernel já segue as duas regras.
    unsafe {
        // Sem isto, o bit "não executa" das tabelas seria um erro.
        escrever_msr(msr::EFER, ler_msr(msr::EFER) | PERMITE_NAO_EXECUTAR);
        // Sem isto, o kernel poderia escrever em páginas só de leitura.
        asm!("mov {t}, cr0", "or {t}, {bit}", "mov cr0, {t}",
             t = out(reg) _, bit = in(reg) PROTEGE_ATE_DO_KERNEL, options(nostack));
    }
}

/// Liga a instrução `syscall`, que passa a saltar para `entrada`.
///
/// # Safety
/// `entrada` precisa saber que chega com a pilha do programa e sem interrupções.
pub unsafe fn ligar_chamadas(entrada: u64) {
    const PERMITE_SYSCALL: u64 = 1;
    // Bits de rflags que o programa não pode trazer para dentro do kernel:
    // passo a passo, interrupções, direção, tarefa aninhada e alinhamento.
    const DESLIGAR_AO_ENTRAR: u64 = 1 << 8 | 1 << 9 | 1 << 10 | 1 << 14 | 1 << 18;
    // SAFETY: garantido por quem chama.
    unsafe {
        escrever_msr(msr::STAR, (segmentos::CODIGO as u64) << 32);
        escrever_msr(msr::LSTAR, entrada);
        escrever_msr(msr::SFMASK, DESLIGAR_AO_ENTRAR);
        escrever_msr(msr::EFER, ler_msr(msr::EFER) | PERMITE_SYSCALL);
    }
}

/// Passa a usar outras tabelas de páginas. A CPU esquece as traduções antigas.
///
/// # Safety
/// O mapa novo precisa conter tudo o que o kernel está usando.
pub unsafe fn trocar_mapa(raiz: u64) {
    // SAFETY: garantido por quem chama.
    unsafe { asm!("mov cr3, {}", in(reg) raiz, options(nostack, preserves_flags)) };
}

/// Roda `acao` com as interrupções desligadas e depois as deixa como estavam.
pub fn sem_interrupcoes<R>(acao: impl FnOnce() -> R) -> R {
    const LIGADAS: u64 = 1 << 9;
    let estado: u64;
    // SAFETY: desligar interrupções só adia o que chegaria agora.
    unsafe { asm!("pushfq", "pop {}", "cli", out(reg) estado) };
    let resultado = acao();
    if estado & LIGADAS != 0 {
        ligar_interrupcoes();
    }
    resultado
}

/// A partir daqui, o relógio pode interromper o que estiver rodando.
pub fn ligar_interrupcoes() {
    // SAFETY: a tabela de exceções está pronta desde o começo do kernel.
    unsafe { asm!("sti", options(nostack)) };
}

pub fn dormir_ate_interrupcao() {
    // SAFETY: a CPU só dorme; a próxima interrupção a acorda.
    unsafe { asm!("hlt", options(nostack)) };
}

/// Endereço físico do APIC local, ou `None` se ele não atende pela memória.
pub fn base_do_apic() -> Option<u64> {
    const SO_POR_REGISTRADORES: u64 = 1 << 10; // modo x2APIC
    const LIGADO: u64 = 1 << 11;
    let valor = ler_msr(msr::APIC_BASE);
    (valor & (LIGADO | SO_POR_REGISTRADORES) == LIGADO).then_some(valor & 0x000f_ffff_ffff_f000)
}

/// Apaga a tradução de um endereço que a CPU tenha guardado (a TLB).
pub fn esquecer_traducao(endereco: u64) {
    // SAFETY: no pior caso, a CPU consulta as tabelas de novo.
    unsafe { asm!("invlpg [{}]", in(reg) endereco, options(nostack, preserves_flags)) };
}

/// O endereço que causou a última falta de página.
pub fn endereco_da_falta() -> u64 {
    let endereco;
    // SAFETY: só lê um registrador.
    unsafe { asm!("mov {}, cr2", out(reg) endereco, options(nomem, nostack, preserves_flags)) };
    endereco
}

/// Continua em `funcao`, com uma pilha nova. A antiga fica para trás.
///
/// # Safety
/// `topo` precisa ser o fim de uma pilha mapeada, alinhado a 16 bytes.
pub unsafe fn trocar_pilha(topo: u64, funcao: extern "C" fn() -> !) -> ! {
    // SAFETY: garantido por quem chama. `rbp` zerado marca o início da pilha.
    unsafe {
        asm!("mov rsp, {}", "xor ebp, ebp", "call {}",
             in(reg) topo, in(reg) funcao, options(noreturn));
    }
}

/// Para a CPU de vez.
fn parar() -> ! {
    loop {
        // SAFETY: desligar interrupções e dormir não toca na memória.
        unsafe { asm!("cli", "hlt", options(nomem, nostack)) };
    }
}

#[derive(Clone, Copy)]
pub enum Resultado {
    Sucesso = 0x10,
    Falha = 0x11,
}

/// Fim do kernel. Nos testes, avisa o QEMU do resultado antes de parar.
pub fn encerrar(resultado: Resultado) -> ! {
    if cfg!(feature = "teste") {
        // SAFETY: 0xf4 é a porta do `isa-debug-exit`, que o script de teste liga.
        unsafe { escrever_porta(0xf4, resultado as u8) };
    }
    parar()
}
