//! O mínimo para escrever um programa sem a libSystem: as chamadas ao kernel,
//! o início do programa e um `println!`.
//!
//! Nada aqui é específico do Xerém. Os mesmos binários rodam no XNU.

#![no_std]

pub mod mach;
pub mod servicos;

use core::arch::{asm, global_asm};
use core::ffi::{CStr, c_char};
use core::fmt;

/// O número de um erro, como o kernel o devolve.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Errno(pub u64);

/// Faz uma chamada da classe BSD. Algumas devolvem dois valores.
fn chamar(numero: u64, a: u64, b: u64, c: u64, d: u64) -> Result<(u64, u64), Errno> {
    const CLASSE_BSD: u64 = 2 << 24;
    let (valor, segundo, erro): (u64, u64, u8);
    // SAFETY: o kernel só mexe na memória que os argumentos indicam, e as
    // funções abaixo só passam memória válida.
    unsafe {
        asm!(
            "syscall",
            "setc {erro}",
            erro = lateout(reg_byte) erro,
            inlateout("rax") CLASSE_BSD | numero => valor,
            in("rdi") a, in("rsi") b, inlateout("rdx") c => segundo, in("r10") d,
            lateout("rcx") _, lateout("r11") _,
        );
    }
    if erro == 0 { Ok((valor, segundo)) } else { Err(Errno(valor)) }
}

pub fn sair(codigo: u8) -> ! {
    _ = chamar(1, codigo as u64, 0, 0, 0);
    unreachable!()
}

/// De que lado do `fork` estamos.
pub enum Lado {
    Pai(u64),
    Filho,
}

pub fn fork() -> Result<Lado, Errno> {
    // Nos dois lados, o primeiro valor é um número de processo. O segundo é que
    // diz quem somos: 1 no filho, 0 no pai.
    chamar(2, 0, 0, 0, 0).map(|(pid, filho)| if filho == 1 { Lado::Filho } else { Lado::Pai(pid) })
}

pub fn read(fd: u64, destino: &mut [u8]) -> Result<usize, Errno> {
    chamar(3, fd, destino.as_mut_ptr() as u64, destino.len() as u64, 0).map(|r| r.0 as usize)
}

pub fn write(fd: u64, origem: &[u8]) -> Result<usize, Errno> {
    chamar(4, fd, origem.as_ptr() as u64, origem.len() as u64, 0).map(|r| r.0 as usize)
}

/// Abre para leitura ou, com `O_WRONLY` e `O_RDWR`, para escrita.
pub fn open(caminho: &CStr, modo: u64) -> Result<u64, Errno> {
    chamar(5, caminho.as_ptr() as u64, modo, 0, 0).map(|r| r.0)
}

pub const O_RDONLY: u64 = 0;
pub const O_RDWR: u64 = 2;

pub fn close(fd: u64) -> Result<(), Errno> {
    chamar(6, fd, 0, 0, 0).map(|_| ())
}

pub const QUALQUER: u64 = u64::MAX; // -1
pub const SEM_ESPERAR: u64 = 1;

/// Devolve o número do filho que terminou e como. Zero: nenhum terminou ainda.
pub fn wait4(pid: u64, opcoes: u64) -> Result<(u64, Status), Errno> {
    let mut status = 0u32;
    let (pid, _) = chamar(7, pid, &raw mut status as u64, opcoes, 0)?;
    Ok((pid, Status(status)))
}

/// `wait4` com um endereço qualquer para o status, para testar o kernel.
///
/// # Safety
/// O kernel escreve 4 bytes ali, se puder.
pub unsafe fn wait4_em(pid: u64, status: *mut u32) -> Result<u64, Errno> {
    chamar(7, pid, status as u64, 0, 0).map(|r| r.0)
}

/// O código de saída fica no segundo byte; o sinal, nos 7 bits de baixo.
#[derive(Clone, Copy)]
pub struct Status(pub u32);

impl Status {
    pub fn codigo(self) -> Option<u32> {
        (self.0 & 0x7f == 0).then_some(self.0 >> 8 & 0xff)
    }

    pub fn sinal(self) -> Option<u32> {
        let sinal = self.0 & 0x7f;
        (sinal != 0).then_some(sinal)
    }
}

pub fn getpid() -> u64 {
    chamar(20, 0, 0, 0, 0).map_or(0, |r| r.0)
}

pub fn getppid() -> u64 {
    chamar(39, 0, 0, 0, 0).map_or(0, |r| r.0)
}

/// Um descritor que se fecha sozinho quando sai de cena, mesmo em caso de erro.
pub struct Ponta(pub u64);

impl Drop for Ponta {
    fn drop(&mut self) {
        _ = close(self.0);
    }
}

/// Devolve (lado de leitura, lado de escrita).
pub fn pipe() -> Result<(u64, u64), Errno> {
    chamar(42, 0, 0, 0, 0)
}

/// Troca o programa deste processo por outro. Só volta em caso de erro.
///
/// # Safety
/// `argumentos` precisa terminar em nulo e apontar para textos válidos.
pub unsafe fn execve(caminho: *const c_char, argumentos: *const *const c_char) -> Errno {
    let ambiente: [*const c_char; 1] = [core::ptr::null()];
    match chamar(59, caminho as u64, argumentos as u64, ambiente.as_ptr() as u64, 0) {
        Err(erro) => erro,
        Ok(_) => unreachable!(),
    }
}

pub fn dup2(de: u64, para: u64) -> Result<(), Errno> {
    chamar(90, de, para, 0, 0).map(|_| ())
}

pub enum De {
    Inicio = 0,
    Atual = 1,
    Fim = 2,
}

pub fn lseek(fd: u64, distancia: i64, de: De) -> Result<u64, Errno> {
    chamar(199, fd, distancia as u64, de as u64, 0).map(|r| r.0)
}

/// Os argumentos, como o kernel os deixou na pilha.
#[derive(Clone, Copy)]
pub struct Argumentos(*const u64);

impl Argumentos {
    pub fn quantos(self) -> usize {
        // SAFETY: a primeira palavra da pilha é a quantidade.
        unsafe { *self.0 as usize }
    }

    pub fn iter(self) -> impl Iterator<Item = &'static CStr> {
        // SAFETY: depois da quantidade vêm os endereços, todos válidos.
        (1..=self.quantos()).map(move |i| unsafe { CStr::from_ptr(*self.0.add(i) as *const _) })
    }
}

// A primeira instrução do programa. Guarda onde estão os argumentos e alinha a
// pilha em 16, porque o kernel só garante 8 e o Rust conta com 16.
global_asm!(".globl inicio", "inicio:", "mov rdi, rsp", "and rsp, -16", "call preparar", "ud2");

unsafe extern "Rust" {
    fn principal_do_programa(argumentos: Argumentos) -> u8;
}

#[unsafe(no_mangle)]
extern "C" fn preparar(pilha: *const u64) -> ! {
    // SAFETY: a macro `principal!` define esta função em todo programa.
    sair(unsafe { principal_do_programa(Argumentos(pilha)) })
}

/// Diz qual função é a principal. Ela devolve o código de saída.
#[macro_export]
macro_rules! principal {
    ($funcao:path) => {
        #[unsafe(no_mangle)]
        fn principal_do_programa(argumentos: $crate::Argumentos) -> u8 {
            $funcao(argumentos)
        }
    };
}

pub struct Saida;

impl fmt::Write for Saida {
    fn write_str(&mut self, texto: &str) -> fmt::Result {
        write(1, texto.as_bytes()).map(|_| ()).map_err(|_| fmt::Error)
    }
}

#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => {{ use core::fmt::Write; _ = write!($crate::Saida, $($arg)*); }};
}

#[macro_export]
macro_rules! println {
    ($($arg:tt)*) => {{ use core::fmt::Write; _ = writeln!($crate::Saida, $($arg)*); }};
}

#[panic_handler]
fn panico(info: &core::panic::PanicInfo) -> ! {
    println!("{info}");
    sair(101)
}
