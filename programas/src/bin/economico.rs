//! Usa de tudo um pouco, em silêncio, e aceita qualquer recusa.
//!
//! O kernel o roda muitas vezes, cada vez com um pouco mais de memória, para
//! que ela acabe em todos os pontos possíveis.
#![no_std]
#![no_main]

use core::ptr::null;
use programas::mach::{direito::*, modo::*, *};
use programas::{Argumentos, Errno, Lado, QUALQUER, close, execve, fork, pipe, sair, wait4};

programas::principal!(principal);

fn principal(_: Argumentos) -> u8 {
    // As portas vêm primeiro porque gastam menos: depois dos processos, já
    // haveria memória para elas.
    (portas().is_err() || processos().is_err()) as u8
}

fn processos() -> Result<(), Errno> {
    let (leitura, escrita) = pipe()?;
    if let Lado::Filho = fork()? {
        let cat = c"/xerem/cat".as_ptr();
        // SAFETY: a lista termina em nulo.
        unsafe { execve(cat, [cat, null()].as_ptr()) };
        sair(1);
    }
    let (_, status) = wait4(QUALQUER, 0)?;
    close(leitura)?;
    close(escrita)?;
    if status.codigo() == Some(0) { Ok(()) } else { Err(Errno(0)) }
}

/// Uma mensagem que leva uma porta. O começo serve também para recebê-la.
#[derive(Default)]
#[repr(C)]
struct Pacote {
    cabecalho: Cabecalho,
    quantas: u32,
    porta: PortaNoCorpo,
    rabicho: [u32; 2],
}

// SAFETY: só tem números.
unsafe impl Mensagem for Pacote {}

fn portas() -> Result<(), Codigo> {
    let certo = |codigo| if codigo == OK { Ok(()) } else { Err(codigo) };
    let porta = port_allocate(RECEBER)?;
    certo(bootstrap::trocar(porta, MAKE_SEND))?;
    let achada = bootstrap::ler()?;

    let mut pacote = Pacote { quantas: 1, ..Default::default() };
    pacote.cabecalho.bits = COMPLEXA | bits(COPY_SEND, MAKE_SEND_ONCE);
    pacote.cabecalho.remota = achada;
    pacote.cabecalho.local = porta;
    pacote.porta = PortaNoCorpo::nova(porta, MAKE_SEND_ONCE);
    certo(enviar(&mut pacote))?;
    certo(receber(porta, &mut pacote))?;

    // Uma porta que muda de dono, passa por um conjunto e volta.
    let conjunto = port_allocate(CONJUNTO)?;
    certo(port_insert_member(porta, conjunto))?;
    let viajante = port_allocate(RECEBER)?;
    certo(pedir_de_volta(viajante, porta))?;
    pacote.cabecalho = Cabecalho { bits: COMPLEXA, remota: achada, ..Default::default() };
    pacote.cabecalho.bits |= bits(COPY_SEND, 0);
    pacote.porta = PortaNoCorpo::nova(viajante, MOVE_RECEIVE);
    certo(enviar(&mut pacote))?;
    certo(receber(conjunto, &mut pacote))?;
    certo(port_mod_refs(pacote.porta.nome, RECEBER, -1))?;
    certo(receber(conjunto, &mut pacote))?;
    certo(port_mod_refs(pacote.porta.nome, RECEBER, -1))?;

    let memoria = vm_allocate(0, 3 * 4096, EM_QUALQUER_LUGAR)?;
    // SAFETY: a memória acabou de chegar, e ninguém mais a conhece.
    certo(unsafe { vm_deallocate(memoria, 3 * 4096) })
}
