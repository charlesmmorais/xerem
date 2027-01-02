//! open, read, lseek e close, usando o próprio executável como cobaia.
#![no_std]
#![no_main]

use programas::{
    Argumentos, De, Lado, O_RDONLY, O_RDWR, QUALQUER, close, dup2, fork, lseek, open, println,
    read, sair, wait4, write,
};

programas::principal!(principal);

fn principal(_: Argumentos) -> u8 {
    const EU: &core::ffi::CStr = c"/xerem/arquivo";
    let mut bytes = [0; 4];

    let fd = open(EU, O_RDONLY).unwrap();
    println!("descritor {fd}");
    println!("leu {:?}", read(fd, &mut bytes));
    println!("mágico: {bytes:02x?}");

    println!("posição {:?}", lseek(fd, 0, De::Atual));
    let fim = lseek(fd, 0, De::Fim).unwrap();
    println!("tamanho em páginas inteiras: {}", fim > 0 && fim.is_multiple_of(4096));
    println!("ler no fim: {:?}", read(fd, &mut bytes));
    println!("ir além do fim: {}", lseek(fd, 100, De::Fim) == Ok(fim + 100));
    println!("ler além do fim: {:?}", read(fd, &mut bytes));
    println!("ir antes do início: {:?}", lseek(fd, -1, De::Inicio));
    println!("escrever: {:?}", write(fd, b"x"));

    // Pai e filho dividem a mesma posição.
    lseek(fd, 0, De::Inicio).unwrap();
    if let Lado::Filho = fork().unwrap() {
        read(fd, &mut bytes).unwrap();
        sair(0);
    }
    wait4(QUALQUER, 0).unwrap();
    println!("posição depois que o filho leu: {:?}", lseek(fd, 0, De::Atual));

    dup2(fd, 9).unwrap();
    close(fd).unwrap();
    println!("fechado: {:?}", read(fd, &mut bytes));
    println!("a cópia segue: {:?}", read(9, &mut bytes));
    println!("fechar duas vezes: {:?}", close(fd));
    println!("o menor livre: {:?}", open(EU, O_RDONLY));
    println!("não existe: {:?}", open(c"/xerem/nao-existe", O_RDONLY));
    println!("copiar o que não há: {:?}", dup2(77, 5));

    let nada = open(c"/dev/null", O_RDWR).unwrap();
    println!("nada: {:?} {:?}", read(nada, &mut bytes), write(nada, b"abc"));

    // SAFETY: nenhuma. É o código do programa, que não pode ser escrito, e o
    // kernel é que precisa recusar este destino.
    let proibido = unsafe { core::slice::from_raw_parts_mut(0x1_0000_1000 as *mut u8, 4) };
    println!("ler por cima do código: {:?}", read(9, proibido));
    0
}
