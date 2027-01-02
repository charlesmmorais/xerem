//! pipe: um processo escreve, outro lê, e o kernel faz cada um esperar o outro.
#![no_std]
#![no_main]

use programas::{
    Argumentos, De, Lado, QUALQUER, close, fork, lseek, pipe, println, read, sair, wait4, write,
};

programas::principal!(principal);

const TOTAL: usize = 200_000; // muito mais do que cabe no tubo

fn principal(_: Argumentos) -> u8 {
    let (leitura, escrita) = pipe().unwrap();
    println!("descritores {leitura} e {escrita}");
    println!("posição de um tubo: {:?}", lseek(leitura, 0, De::Atual));
    println!("escrever no lado de leitura: {:?}", write(leitura, b"x"));
    println!("ler do lado de escrita: {:?}", read(escrita, &mut [0]));

    if let Lado::Filho = fork().unwrap() {
        close(leitura).unwrap();
        let mut pedaco = [0u8; 1000];
        for inicio in (0..TOTAL).step_by(pedaco.len()) {
            pedaco.iter_mut().enumerate().for_each(|(i, b)| *b = (inicio + i) as u8);
            assert_eq!(write(escrita, &pedaco), Ok(pedaco.len()));
        }
        sair(0);
    }
    close(escrita).unwrap();
    let (mut lidos, mut certos) = (0, true);
    let mut pedaco = [0u8; 777];
    loop {
        let quantos = read(leitura, &mut pedaco).unwrap();
        if quantos == 0 {
            break; // ninguém mais pode escrever
        }
        certos &= pedaco[..quantos].iter().enumerate().all(|(i, &b)| b == (lidos + i) as u8);
        lidos += quantos;
    }
    println!("leu {lidos}, tudo certo: {certos}");
    wait4(QUALQUER, 0).unwrap();
    close(leitura).unwrap();

    // Escrever sem ninguém para ler encerra o programa.
    let (leitura, escrita) = pipe().unwrap();
    close(leitura).unwrap();
    if let Lado::Filho = fork().unwrap() {
        println!("sem leitor: {:?}", write(escrita, b"x"));
        sair(0);
    }
    println!("status {:#x}", wait4(QUALQUER, 0).unwrap().1.0);
    0
}
