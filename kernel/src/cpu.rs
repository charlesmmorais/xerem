//! As poucas instruções que o Rust não oferece como linguagem.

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

/// Troca as tabelas de páginas e liga as duas proteções de que elas dependem.
///
/// # Safety
/// O mapa novo precisa conter tudo o que o kernel está usando.
pub unsafe fn usar_tabelas(raiz: u64) {
    const EFER: u32 = 0xc000_0080;
    const PERMITE_NAO_EXECUTAR: u32 = 1 << 11;
    const PROTEGE_ATE_DO_KERNEL: u64 = 1 << 16;
    // SAFETY: garantido por quem chama.
    unsafe {
        // Sem isto, o bit "não executa" das tabelas seria um erro.
        asm!("rdmsr", "or eax, {bit}", "wrmsr", bit = const PERMITE_NAO_EXECUTAR,
             in("ecx") EFER, out("eax") _, out("edx") _, options(nostack));
        // Sem isto, o kernel poderia escrever em páginas só de leitura.
        asm!("mov {t}, cr0", "or {t}, {bit}", "mov cr0, {t}",
             t = out(reg) _, bit = in(reg) PROTEGE_ATE_DO_KERNEL, options(nostack));
        asm!("mov cr3, {}", in(reg) raiz, options(nostack, preserves_flags));
    }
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
