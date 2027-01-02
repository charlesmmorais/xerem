//! Copia arquivos para a saída. Sem argumentos, copia a entrada.
#![no_std]
#![no_main]

use programas::{Argumentos, Errno, O_RDONLY, close, open, println, read, write};

programas::principal!(principal);

fn principal(argumentos: Argumentos) -> u8 {
    if argumentos.quantos() <= 1 {
        return copiar(0).is_err() as u8;
    }
    for nome in argumentos.iter().skip(1) {
        let resultado = open(nome, O_RDONLY).and_then(|fd| copiar(fd).and_then(|_| close(fd)));
        if let Err(Errno(erro)) = resultado {
            println!("cat: {}: erro {erro}", nome.to_str().unwrap_or("?"));
            return 1;
        }
    }
    0
}

fn copiar(fd: u64) -> Result<(), Errno> {
    let mut pedaco = [0; 512];
    loop {
        match read(fd, &mut pedaco)? {
            0 => return Ok(()),
            lidos => _ = write(1, &pedaco[..lidos])?,
        }
    }
}
