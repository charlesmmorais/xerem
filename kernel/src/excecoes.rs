//! Exceções: o que a CPU faz quando uma instrução não pode ser executada.
//!
//! Ela para o que estava fazendo, guarda onde estava e salta para um endereço
//! que nós escolhemos. Sem isso, qualquer erro reinicia a máquina.
//!
//! Interrupções de dispositivos, como o relógio, chegam pelo mesmo caminho.

use crate::cpu::{self, RegistroDeTabela};
use crate::memoria::Virtual;
use crate::relogio;
use crate::segmentos;
use crate::unico::Unico;
use core::arch::global_asm;
use core::fmt;
use core::mem::size_of;

const QUANTAS: usize = 48; // 32 da própria CPU e 16 para dispositivos
const FALTA_DUPLA: usize = 8;
const FALTA_DE_PAGINA: usize = 14;

// Uma entrada de 16 bytes para cada exceção. Algumas empilham um código de
// erro e outras não; nas que não, empilhamos zero para ficarem todas iguais.
// Depois salvamos os registradores e chamamos `tratar`, em Rust.
global_asm!(
    ".altmacro",
    ".macro entrada numero",
    ".balign 16",
    ".if ((0x60227d00 >> \\numero) & 1) == 0", // bit ligado = empilha código
    "push 0",
    ".endif",
    "push \\numero",
    "jmp salvar_e_tratar",
    ".endm",
    ".balign 16",
    ".globl entradas_de_excecao", // visível para o Rust
    "entradas_de_excecao:",
    ".set n, 0",
    ".rept {quantas}",
    "entrada %n",
    ".set n, n + 1",
    ".endr",
    ".noaltmacro",
    "salvar_e_tratar:",
    "push rax; push rbx; push rcx; push rdx; push rsi; push rdi; push rbp",
    "push r8; push r9; push r10; push r11; push r12; push r13; push r14; push r15",
    "mov rdi, rsp", // o que acabamos de empilhar é a struct `Quadro`
    "cld",
    "call {tratar}",
    "pop r15; pop r14; pop r13; pop r12; pop r11; pop r10; pop r9; pop r8",
    "pop rbp; pop rdi; pop rsi; pop rdx; pop rcx; pop rbx; pop rax",
    "add rsp, 16", // número e código de erro
    "iretq",
    tratar = sym tratar,
    quantas = const QUANTAS,
);

/// O estado do programa interrompido, na ordem em que foi empilhado.
/// Mudar um campo aqui muda o registrador quando a exceção retorna.
#[repr(C)]
struct Quadro {
    r15_a_r8: [u64; 8],
    rbp: u64,
    rdi: u64,
    rsi: u64,
    rdx: u64,
    rcx: u64,
    rbx: u64,
    rax: u64,
    numero: u64,
    codigo: u64,
    // Daqui em diante, quem empilha é a CPU.
    rip: u64,
    cs: u64,
    rflags: u64,
    rsp: u64,
    ss: u64,
}

// Acessos à memória que podem falhar sem derrubar o kernel. Devolvem ACESSO_OK
// ou, se a CPU recusar, o código de erro que `tratar` põe em rax.
global_asm!(
    ".globl tentar_ler, tentar_escrever",
    "tentar_ler:",
    "2: mov al, [rdi]",
    "mov rax, {ok}",
    "ret",
    "tentar_escrever:",
    "3: lock or byte ptr [rdi], 0", // escreve sem mudar o valor
    "mov rax, {ok}",
    "ret",
    "4: ret",
    // Se a instrução da esquerda falhar, continue na da direita.
    ".pushsection .rodata.recuperacao, \"a\"",
    ".quad 2b, 4b",
    ".quad 3b, 4b",
    ".popsection",
    ok = const ACESSO_OK as i32,
);

const ACESSO_OK: i64 = -1;

unsafe extern "C" {
    static entradas_de_excecao: u8;
    static recuperacao_inicio: [u64; 2];
    static recuperacao_fim: [u64; 2];
    fn tentar_ler(endereco: u64) -> i64;
    fn tentar_escrever(endereco: u64) -> i64;
}

/// Por que a CPU recusou um acesso à memória.
#[derive(Debug, PartialEq, Eq)]
pub enum Recusa {
    SemPagina,
    SemPermissao,
}

impl Recusa {
    fn do_codigo(codigo: u64) -> Self {
        // Bit 0: a página existia, mas não permitia aquilo.
        if codigo & 1 == 0 { Self::SemPagina } else { Self::SemPermissao }
    }
}

impl fmt::Display for Recusa {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::SemPagina => "não há página ali",
            Self::SemPermissao => "a página não permite",
        })
    }
}

fn resultado(valor: i64) -> Result<(), Recusa> {
    if valor == ACESSO_OK { Ok(()) } else { Err(Recusa::do_codigo(valor as u64)) }
}

/// Lê um byte só para saber se é possível.
pub fn experimentar_leitura(endereco: Virtual) -> Result<(), Recusa> {
    // SAFETY: se a leitura falhar, a tabela de recuperação a contorna.
    resultado(unsafe { tentar_ler(endereco.0) })
}

/// Regrava um byte com o valor que ele já tem, só para saber se é possível.
pub fn experimentar_escrita(endereco: Virtual) -> Result<(), Recusa> {
    // SAFETY: a memória não muda, e uma falha é contornada como na leitura.
    resultado(unsafe { tentar_escrever(endereco.0) })
}

extern "C" fn tratar(quadro: &mut Quadro) {
    match quadro.numero {
        // Pode trocar de thread. Nesse caso, só volta aqui, e ao programa
        // interrompido, quando esta thread for escolhida de novo.
        relogio::INTERRUPCAO => return relogio::tique(),
        relogio::INTERRUPCAO_FALSA => return,
        _ => {}
    }

    if quadro.numero == FALTA_DE_PAGINA as u64
        && let Some(destino) = recuperacao(quadro.rip)
    {
        quadro.rax = quadro.codigo;
        quadro.rip = destino;
        return;
    }

    let (numero, rip, rsp) = (quadro.numero, quadro.rip, quadro.rsp);
    match numero as usize {
        FALTA_DE_PAGINA => {
            let verbo = match quadro.codigo {
                c if c & 0x10 != 0 => "executar",
                c if c & 0x02 != 0 => "escrever em",
                _ => "ler",
            };
            let endereco = cpu::endereco_da_falta();
            let motivo = Recusa::do_codigo(quadro.codigo);
            panic!("ao {verbo} {endereco:#x}: {motivo} (rip {rip:#x}, rsp {rsp:#x})");
        }
        FALTA_DUPLA => panic!("falta dupla: a pilha estourou? (rip {rip:#x}, rsp {rsp:#x})"),
        _ => {
            let codigo = quadro.codigo;
            panic!("exceção {numero}, código {codigo:#x} (rip {rip:#x}, rsp {rsp:#x})");
        }
    }
}

/// Onde continuar se a instrução em `rip` falhar, caso isso esteja previsto.
fn recuperacao(rip: u64) -> Option<u64> {
    let inicio = &raw const recuperacao_inicio;
    let fim = &raw const recuperacao_fim;
    // SAFETY: o linker.ld junta todos os pares entre essas duas marcas.
    let tabela = unsafe { core::slice::from_raw_parts(inicio, fim.offset_from(inicio) as usize) };
    tabela.iter().find(|par| par[0] == rip).map(|par| par[1])
}

/// Monta a IDT, a tabela que leva cada exceção à sua entrada.
pub fn iniciar() {
    static TABELA: Unico<[[u64; 2]; QUANTAS]> = Unico::novo([[0; 2]; QUANTAS]);

    let tabela = TABELA.usar(|t| {
        for (numero, porta) in t.iter_mut().enumerate() {
            let entrada = &raw const entradas_de_excecao as u64 + 16 * numero as u64;
            // A falta dupla acontece quando nem a pilha atual serve mais.
            let pilha = if numero == FALTA_DUPLA { segmentos::PILHA_DE_EMERGENCIA } else { 0 };
            porta[0] = (entrada & 0xffff)
                | (segmentos::CODIGO as u64) << 16
                | (pilha as u64) << 32
                | 0x8e << 40 // presente, e desliga interrupções ao entrar
                | (entrada >> 16 & 0xffff) << 48;
            porta[1] = entrada >> 32;
        }
        &raw const *t as u64
    });

    let registro = RegistroDeTabela::novo(size_of::<[[u64; 2]; QUANTAS]>(), tabela);
    // SAFETY: a tabela é global e todas as entradas apontam para código válido.
    unsafe { cpu::usar_excecoes(&registro) };
}
