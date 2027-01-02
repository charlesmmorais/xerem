//! Escreve os argumentos, separados por espaço.
#![no_std]
#![no_main]

use programas::{Argumentos, print, println, write};

programas::principal!(principal);

fn principal(argumentos: Argumentos) -> u8 {
    for (i, argumento) in argumentos.iter().skip(1).enumerate() {
        if i > 0 {
            print!(" ");
        }
        _ = write(1, argumento.to_bytes());
    }
    println!();
    0
}
