//! Exceções: o que a CPU faz quando uma instrução não pode ser executada.
//!
//! Ela para o que estava fazendo, guarda onde estava e salta para um endereço
//! que nós escolhemos. Sem isso, qualquer erro reinicia a máquina.
//!
//! Interrupções de dispositivos, como o relógio, chegam pelo mesmo caminho, e
//! as chamadas que os programas fazem ao kernel também.

use crate::cpu::{self, RegistroDeTabela};
use crate::memoria::{self, Virtual, tabelas::separar};
use crate::segmentos;
use crate::unico::Unico;
use crate::{chamadas, processos, relogio, threads};
use core::arch::global_asm;
use core::fmt;
use core::mem::size_of;
use core::sync::atomic::AtomicU64;

const QUANTAS: usize = 48; // 32 da própria CPU e 16 para dispositivos
const FALTA_DUPLA: usize = 8;
const FALTA_DE_PAGINA: usize = 14;
/// Não é uma exceção: marca os quadros montados por `entrada_de_chamada`.
const CHAMADA: u64 = 256;

static RSP_DO_PROGRAMA: AtomicU64 = AtomicU64::new(0);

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
    "restaurar:",
    "pop r15; pop r14; pop r13; pop r12; pop r11; pop r10; pop r9; pop r8",
    "pop rbp; pop rdi; pop rsi; pop rdx; pop rcx; pop rbx; pop rax",
    "add rsp, 16", // número e código de erro
    "iretq",
    // voltar_para(quadro): como se `quadro` tivesse acabado de ser interrompido.
    ".globl voltar_para",
    "voltar_para:",
    "mov rsp, rdi",
    "jmp restaurar",
    // A instrução `syscall` chega aqui. Ela guarda rip em rcx e rflags em r11,
    // mas deixa a pilha do programa. Trocamos de pilha e montamos um quadro
    // igual ao das exceções. Guardar rsp em um lugar fixo só é seguro porque
    // há uma CPU só e as interrupções estão desligadas.
    ".globl entrada_de_chamada",
    "entrada_de_chamada:",
    "mov [rip + {rsp_do_programa}], rsp",
    "mov rsp, [rip + {pilha}]",
    "push {ss}",
    "push qword ptr [rip + {rsp_do_programa}]",
    "push r11",
    "push {cs}",
    "push rcx",
    "push 0", // sem código de erro
    "push {chamada}",
    "jmp salvar_e_tratar",
    tratar = sym tratar,
    quantas = const QUANTAS,
    rsp_do_programa = sym RSP_DO_PROGRAMA,
    pilha = sym segmentos::PILHA_DAS_CHAMADAS,
    ss = const segmentos::DADOS_DO_USUARIO,
    cs = const segmentos::CODIGO_DO_USUARIO,
    chamada = const CHAMADA,
);

/// O estado do programa interrompido, na ordem em que foi empilhado.
/// Mudar um campo aqui muda o registrador quando a exceção retorna.
#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Quadro {
    r15: u64,
    r14: u64,
    r13: u64,
    r12: u64,
    r11: u64,
    pub r10: u64,
    pub r9: u64,
    pub r8: u64,
    rbp: u64,
    pub rdi: u64,
    pub rsi: u64,
    pub rdx: u64,
    rcx: u64,
    rbx: u64,
    pub rax: u64,
    numero: u64,
    codigo: u64,
    // Daqui em diante, quem empilha é a CPU.
    rip: u64,
    cs: u64,
    rflags: u64,
    rsp: u64,
    ss: u64,
}

const CARRY: u64 = 1;

impl Quadro {
    /// Estado inicial de um programa: tudo zerado, menos onde começa e a pilha.
    pub fn de_programa(entrada: Virtual, pilha: Virtual) -> Self {
        const INTERRUPCOES_LIGADAS: u64 = 1 << 9;
        Self {
            rip: entrada.0,
            rsp: pilha.0,
            cs: segmentos::CODIGO_DO_USUARIO as u64,
            ss: segmentos::DADOS_DO_USUARIO as u64,
            rflags: INTERRUPCOES_LIGADAS,
            ..Self::default()
        }
    }

    /// O mesmo estado, mas com a resposta de uma chamada que deu certo.
    pub fn respondendo(&self, primeiro: u64, segundo: u64) -> Self {
        Self { rax: primeiro, rdx: segundo, rflags: self.rflags & !CARRY, ..*self }
    }

    /// Só seis argumentos cabem em registradores. O sétimo vem na pilha, depois
    /// do endereço de retorno da função que fez a chamada.
    pub fn setimo_argumento(&self) -> Result<u64, Recusa> {
        let mut bytes = [0; 8];
        copiar_do_usuario(Virtual(self.rsp.wrapping_add(8)), &mut bytes)?;
        Ok(u64::from_le_bytes(bytes))
    }

    /// O XNU avisa um erro ligando a flag de carry, com o errno em rax.
    pub fn recusar(&mut self, errno: u64) {
        self.rax = errno;
        self.rflags |= CARRY;
    }

    fn e_de_programa(&self) -> bool {
        self.cs & 3 == 3
    }
}

// Acessos à memória que podem falhar sem derrubar o kernel. Devolvem ACESSO_OK
// ou, se a CPU recusar, o código de erro que `tratar` põe em rax.
global_asm!(
    ".globl tentar_ler, tentar_escrever, copiar",
    "tentar_ler:",
    "2: mov al, [rdi]",
    "mov rax, {ok}",
    "ret",
    "tentar_escrever:",
    "3: lock or byte ptr [rdi], 0", // escreve sem mudar o valor
    "mov rax, {ok}",
    "ret",
    // copiar(destino, origem, tamanho)
    "copiar:",
    "mov rcx, rdx",
    "5: rep movsb",
    "mov rax, {ok}",
    "ret",
    "4: ret",
    // Se a instrução da esquerda falhar, continue na da direita.
    ".pushsection .rodata.recuperacao, \"a\"",
    ".quad 2b, 4b",
    ".quad 3b, 4b",
    ".quad 5b, 4b",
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
    fn copiar(destino: u64, origem: u64, tamanho: usize) -> i64;
    fn voltar_para(quadro: *const Quadro) -> !;
    fn entrada_de_chamada();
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

/// Copia da memória do programa atual, sem confiar no endereço que ele deu.
pub fn copiar_do_usuario(origem: Virtual, destino: &mut [u8]) -> Result<(), Recusa> {
    conferir_limite(origem, destino.len())?;
    // SAFETY: `destino` é nosso, e uma falha na origem é contornada.
    resultado(unsafe { copiar(destino.as_mut_ptr() as u64, origem.0, destino.len()) })
}

/// O caminho inverso. O kernel respeita as páginas de só leitura, então nem por
/// aqui um programa consegue alterar o próprio código.
pub fn copiar_para_o_usuario(origem: &[u8], destino: Virtual) -> Result<(), Recusa> {
    conferir_limite(destino, origem.len())?;
    // SAFETY: o destino está na parte dos programas, e uma falha é contornada.
    resultado(unsafe { copiar(destino.0, origem.as_ptr() as u64, origem.len()) })
}

/// Sem isto, o programa pediria ao kernel que mexesse na memória do próprio
/// kernel. Do que não está mapeado, quem cuida é a tabela de recuperação.
fn conferir_limite(endereco: Virtual, tamanho: usize) -> Result<(), Recusa> {
    match endereco.0.checked_add(tamanho as u64) {
        Some(fim) if fim <= memoria::LIMITE_DO_USUARIO => Ok(()),
        _ => Err(Recusa::SemPagina),
    }
}

/// Começa um programa na thread atual, sem volta.
///
/// Não chamamos o programa: fingimos que ele já rodava e foi interrompido.
/// Ao "retornar", a CPU larga os privilégios de kernel.
pub fn entrar_no_programa(quadro: &Quadro) -> ! {
    assert!(quadro.e_de_programa());
    // SAFETY: o quadro está na pilha desta thread, que não será mais usada até
    // a próxima entrada no kernel, e seus segmentos são de usuário.
    unsafe { voltar_para(quadro) }
}

extern "C" fn tratar(quadro: &mut Quadro) {
    match quadro.numero {
        // Pode trocar de thread. Nesse caso, só volta aqui, e ao programa
        // interrompido, quando esta thread for escolhida de novo.
        relogio::INTERRUPCAO => return relogio::tique(),
        relogio::INTERRUPCAO_FALSA => return,
        CHAMADA => return chamadas::tratar(quadro),
        _ => {}
    }

    // Escrever em uma página dividida não é erro de ninguém: damos uma cópia e
    // repetimos a instrução. Vale também para o kernel, quando ele escreve na
    // memória de um programa.
    const ESCREVEU_ONDE_NAO_PODE: u64 = 0b11;
    let endereco = Virtual(cpu::endereco_da_falta());
    if quadro.numero == FALTA_DE_PAGINA as u64
        && quadro.codigo & ESCREVEU_ONDE_NAO_PODE == ESCREVEU_ONDE_NAO_PODE
        && endereco.0 < memoria::LIMITE_DO_USUARIO
    {
        match separar(threads::raiz_atual(), endereco) {
            Ok(true) => return,
            Ok(false) => {}
            // Não há como explicar a um programa que faltou memória no meio de
            // uma instrução qualquer. Se foi o kernel, a chamada devolve um erro.
            Err(_) if quadro.e_de_programa() => {
                const SIGKILL: u8 = 9;
                processos::encerrar_atual(processos::Fim::Sinal(SIGKILL))
            }
            Err(_) => {}
        }
    }

    if quadro.e_de_programa()
        && let Some(sinal) = sinal_para(quadro)
    {
        processos::encerrar_atual(processos::Fim::Sinal(sinal));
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

/// O sinal com que o XNU encerra um programa que causou esta exceção, ou `None`
/// se o problema não é culpa do programa.
fn sinal_para(quadro: &Quadro) -> Option<u8> {
    const SIGILL: u8 = 4;
    const SIGTRAP: u8 = 5;
    const SIGFPE: u8 = 8;
    const SIGBUS: u8 = 10;
    const SIGSEGV: u8 = 11;
    match quadro.numero as usize {
        0 | 16 | 19 => Some(SIGFPE),
        1 | 3 => Some(SIGTRAP),
        5..=7 | 10..=12 => Some(SIGILL),
        13 => Some(SIGSEGV), // instrução proibida a programas, entre outras
        FALTA_DE_PAGINA => {
            // Para um programa, a memória do kernel é como se não existisse.
            let do_kernel = cpu::endereco_da_falta() >= memoria::LIMITE_DO_USUARIO;
            let existe = Recusa::do_codigo(quadro.codigo) == Recusa::SemPermissao;
            Some(if existe && !do_kernel { SIGBUS } else { SIGSEGV })
        }
        _ => None,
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
    // SAFETY: `entrada_de_chamada` troca de pilha antes de qualquer outra coisa.
    unsafe { cpu::ligar_chamadas(entrada_de_chamada as *const () as u64) };
}
