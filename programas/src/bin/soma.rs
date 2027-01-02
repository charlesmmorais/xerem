//! Um serviço que soma. Não é para rodar à mão: quem o inicia é o `iniciador`,
//! quando alguém pede uma soma.
#![no_std]
#![no_main]

use programas::mach::{modo::*, opcao, *};
use programas::servicos::assumir;
use programas::{Argumentos, println, sair};

programas::principal!(principal);

const SOMAR: u32 = 1;
const CAIR: u32 = 2;

/// Sem pedidos por este tempo, o serviço termina. O próximo o faz voltar.
const PACIENCIA_MS: u32 = 1000;

/// Serve para o pedido e para a resposta.
#[derive(Default)]
#[repr(C)]
struct Conta {
    cabecalho: Cabecalho,
    numeros: [u32; 2],
    rabicho: [u32; 2],
}

// SAFETY: só tem números.
unsafe impl Mensagem for Conta {}

fn principal(argumentos: Argumentos) -> u8 {
    if argumentos.quantos() < 2 {
        println!("soma é um serviço: quem o inicia é o iniciador");
        return 2;
    }
    let Some(porta) = assumir("soma") else { return 1 };
    let mut atendidos = 0;
    loop {
        let mut conta = Conta::default();
        let opcoes = opcao::RECEBER | opcao::PRAZO_PARA_RECEBER;
        let cabem = size_of::<Conta>() as u32;
        // SAFETY: o tamanho é o da conta.
        let codigo =
            unsafe { mach_msg(&mut conta.cabecalho, opcoes, 0, cabem, porta, PACIENCIA_MS) };
        if codigo != OK {
            // Um pedido que chegue agora não se perde: a porta volta para o
            // iniciador com ele dentro.
            return 0;
        }
        match conta.cabecalho.id {
            SOMAR => {
                atendidos += 1;
                let [a, b] = conta.numeros;
                conta.numeros = [a.wrapping_add(b), atendidos];
                conta.cabecalho = Cabecalho {
                    bits: bits(MOVE_SEND_ONCE, 0),
                    remota: conta.cabecalho.remota,
                    id: SOMAR + 100,
                    ..Default::default()
                };
                enviar(&mut conta);
            }
            CAIR => sair(1),
            _ => _ = port_deallocate(conta.cabecalho.remota),
        }
    }
}
