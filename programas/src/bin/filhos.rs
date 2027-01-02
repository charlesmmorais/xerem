//! fork e wait4: dois processos que partem do mesmo ponto e seguem separados.
#![no_std]
#![no_main]

use core::hint::black_box;
use programas::{
    Argumentos, Lado, QUALQUER, SEM_ESPERAR, close, fork, getpid, getppid, pipe, println, read,
    sair, wait4, wait4_em,
};

programas::principal!(principal);

fn principal(_: Argumentos) -> u8 {
    println!("sem filhos: {:?}", wait4(QUALQUER, 0).err());

    let pai = getpid();
    let mut valor = black_box(1);
    let filho = match fork().unwrap() {
        Lado::Filho => {
            valor += black_box(10);
            println!("filho: valor {valor}, pai certo: {}", getppid() == pai);
            sair(5);
        }
        Lado::Pai(pid) => pid,
    };
    let (pid, status) = wait4(filho, 0).unwrap();
    println!("pai: valor {valor}, filho certo: {}, status {:#x}", pid == filho, status.0);
    println!("esperar de novo: {:?}", wait4(filho, 0).err());

    // Um filho que morre por um erro.
    if let Lado::Filho = fork().unwrap() {
        // SAFETY: nenhuma. É o acesso inválido que queremos.
        unsafe { black_box(core::ptr::null::<u8>().wrapping_add(8)).read_volatile() };
        sair(0);
    }
    let (_, status) = wait4(QUALQUER, 0).unwrap();
    println!("filho com erro: status {:#x}", status.0);

    // A cópia da memória leva junto as permissões: o código continua protegido.
    if let Lado::Filho = fork().unwrap() {
        // SAFETY: nenhuma. De novo, é o erro que queremos.
        unsafe { (principal as *const () as *mut u8).write_volatile(0) };
        sair(0);
    }
    let (_, status) = wait4(QUALQUER, 0).unwrap();
    println!("filho que altera o código: status {:#x}", status.0);

    // Um endereço ruim para o status. O resultado do filho se perde?
    let filho = match fork().unwrap() {
        Lado::Filho => sair(6),
        Lado::Pai(pid) => pid,
    };
    // SAFETY: o endereço é inválido de propósito.
    println!("status em lugar nenhum: {:?}", unsafe { wait4_em(filho, 0x10 as *mut u32) });
    println!("pedindo de novo: {:?}", wait4(filho, 0).map(|(pid, s)| (pid == filho, s.0)));

    // Um filho que só termina quando deixamos. Sem esperar, a resposta é zero.
    let (leitura, escrita) = pipe().unwrap();
    let filho = match fork().unwrap() {
        Lado::Filho => {
            close(escrita).unwrap();
            read(leitura, &mut [0]).unwrap(); // dorme até o pai fechar o outro lado
            sair(0);
        }
        Lado::Pai(pid) => pid,
    };
    println!("sem esperar: {}", wait4(filho, SEM_ESPERAR).unwrap().0);
    close(escrita).unwrap();
    println!("esperando: {}", wait4(filho, 0).unwrap().0 == filho);

    // Quem não é filho não pode ser esperado, nem que exista.
    println!("a mim mesmo: {:?}", wait4(pai, 0).err());
    0
}
