//! Um cliente que acha serviços pelo nome, sem saber se estão rodando.
#![no_std]
#![no_main]

use core::ptr::null;
use programas::mach::{modo::*, *};
use programas::servicos::{assumir, pedir, procurar};
use programas::{Argumentos, Errno, execve, println};

programas::principal!(principal);

const SOMAR: u32 = 1;
const CAIR: u32 = 2;

#[derive(Default)]
#[repr(C)]
struct Conta {
    cabecalho: Cabecalho,
    numeros: [u32; 2],
    rabicho: [u32; 2],
}

// SAFETY: só tem números.
unsafe impl Mensagem for Conta {}

fn conta(id: u32, a: u32, b: u32) -> Conta {
    let cabecalho = Cabecalho { id, ..Default::default() };
    Conta { cabecalho, numeros: [a, b], ..Default::default() }
}

/// Pede e mostra a resposta, com quantos pedidos o serviço já atendeu desde que
/// começou.
fn mostrar(servico: Porta, a: u32, b: u32) {
    let mut resposta = Conta::default();
    let codigo = pedir(servico, &mut conta(SOMAR, a, b), &mut resposta);
    match (codigo, resposta.cabecalho.id) {
        (OK, 101) => {
            println!("{a} + {b} = {}, atendimento {}", resposta.numeros[0], resposta.numeros[1])
        }
        (OK, 71) => println!("{a} + {b}: ninguém respondeu"),
        (codigo, id) => println!("{a} + {b}: {codigo:?}, id {id}"),
    }
}

fn principal(argumentos: Argumentos) -> u8 {
    if argumentos.quantos() < 2 {
        // Fora do shell não há um iniciador. Começamos de novo, dentro de um.
        let lista = [c"/xerem/iniciador", c"/xerem/servicos", c"cliente"].map(|t| t.as_ptr());
        let lista = [lista[0], lista[1], lista[2], null()];
        // SAFETY: a lista termina em nulo.
        let Errno(erro) = unsafe { execve(lista[0], lista.as_ptr()) };
        return erro as u8;
    }

    println!("um que não existe: {:?}", procurar("nada"));
    let soma = procurar("soma").unwrap();
    println!("sempre a mesma porta: {}", procurar("soma") == Some(soma));

    println!("o primeiro pedido faz o serviço começar");
    mostrar(soma, 20, 22);
    mostrar(soma, 2, 3);
    println!("tomar o lugar dele: {:?}", assumir("soma"));

    println!("agora ele cai no meio de um pedido");
    let mut resposta = Conta::default();
    pedir(soma, &mut conta(CAIR, 0, 0), &mut resposta);
    println!("o aviso: {}", resposta.cabecalho.id);
    println!("a mesma porta continua valendo, com outro processo atrás dela");
    mostrar(soma, 5, 6);

    println!("três pedidos seguidos, e o primeiro o derruba");
    let caixa = mach_reply_port();
    for (id, a) in [(CAIR, 0), (SOMAR, 7), (SOMAR, 8)] {
        let mut pedido = conta(id, a, 1);
        pedido.cabecalho.bits = bits(COPY_SEND, MAKE_SEND_ONCE);
        pedido.cabecalho.remota = soma;
        pedido.cabecalho.local = caixa;
        enviar(&mut pedido);
    }
    for _ in 0..3 {
        let mut resposta = Conta::default();
        receber(caixa, &mut resposta);
        let [valor, vez] = if resposta.cabecalho.id == 71 { [0, 0] } else { resposta.numeros };
        println!("id {}: {valor}, atendimento {vez}", resposta.cabecalho.id);
    }

    println!("um serviço cujo programa não existe");
    let quebrado = procurar("quebrado").unwrap();
    mostrar(quebrado, 1, 1);
    println!("o iniciador desistiu dele: {:?}", procurar("quebrado"));
    mostrar(quebrado, 1, 1);
    mostrar(soma, 30, 1);
    3
}
