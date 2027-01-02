//! Conjuntos: esperar por várias portas ao mesmo tempo.
#![no_std]
#![no_main]

use programas::mach::{direito::*, modo::*, opcao, *};
use programas::{Argumentos, println};

programas::principal!(principal);

#[derive(Default)]
#[repr(C)]
struct Recado {
    cabecalho: Cabecalho,
    rabicho: [u32; 2],
}

// SAFETY: só tem números.
unsafe impl Mensagem for Recado {}

fn mandar(porta: Porta, modo: u32, id: u32) -> Codigo {
    let cabecalho = Cabecalho { bits: bits(modo, 0), remota: porta, id, ..Default::default() };
    enviar(&mut Recado { cabecalho, ..Default::default() })
}

/// Não espera: tudo o que interessa já está na fila.
fn pegar(de: Porta, opcoes: u32, cabem: u32) -> (Codigo, Cabecalho) {
    let mut recado = Recado::default();
    let opcoes = opcao::RECEBER | opcao::PRAZO_PARA_RECEBER | opcoes;
    // SAFETY: quem chama pede no máximo o tamanho de um recado.
    let codigo = unsafe { mach_msg(&mut recado.cabecalho, opcoes, 0, cabem, de, 0) };
    (codigo, recado.cabecalho)
}

fn principal(_: Argumentos) -> u8 {
    const CABEM: u32 = size_of::<Recado>() as u32;
    let conjunto = port_allocate(CONJUNTO).unwrap();
    let [a, b, fora] = [(); 3].map(|()| port_allocate(RECEBER).unwrap());

    println!(
        "pôr as duas: {:?} {:?}",
        port_insert_member(a, conjunto),
        port_insert_member(b, conjunto)
    );
    println!("pôr de novo: {:?}", port_insert_member(a, conjunto));
    println!("pôr em uma porta: {:?}", port_insert_member(a, b));
    println!("pôr o conjunto: {:?}", port_insert_member(conjunto, conjunto));
    println!("pôr nada: {:?}", port_insert_member(0, conjunto));
    println!("pôr quem não existe: {:?}", port_insert_member(0x7f03, conjunto));
    println!("pôr em quem não existe: {:?}", port_insert_member(a, 0x7f03));
    println!("tirar quem está fora: {:?}", port_extract_member(fora, conjunto));

    println!("vazio: {:?}", pegar(conjunto, 0, CABEM).0);
    for (porta, id) in [(b, 1), (a, 2), (a, 3), (b, 4), (fora, 5), (a, 6)] {
        mandar(porta, MAKE_SEND, id);
    }
    let qual = |h: Cabecalho| {
        if h.local == a {
            'a'
        } else if h.local == b {
            'b'
        } else {
            '?'
        }
    };
    println!("quem é a primeira: {:?}", {
        let (codigo, h) = pegar(conjunto, opcao::SE_NAO_COUBER_DEIXAR | opcao::E_DIZER_DE_QUEM, 24);
        (codigo, qual(h), h.tamanho)
    });
    println!("sem perguntar de quem: {:?}", {
        let (codigo, h) = pegar(conjunto, opcao::SE_NAO_COUBER_DEIXAR, 24);
        (codigo, h.local)
    });
    let mut soma = 0;
    while let (OK, h) = pegar(conjunto, 0, CABEM) {
        println!("de {}: {}", qual(h), h.id);
        soma += h.id;
    }
    println!("soma: {soma}, e a de fora continua lá: {}", pegar(fora, 0, CABEM).1.id);

    // Estar em um conjunto não impede de receber direto.
    mandar(a, MAKE_SEND, 7);
    println!(
        "direto: {}, e no conjunto: {:?}",
        pegar(a, 0, CABEM).1.id,
        pegar(conjunto, 0, CABEM).0
    );

    // Uma porta com mensagens à espera pode entrar, sair e estar em dois.
    let outro = port_allocate(CONJUNTO).unwrap();
    mandar(fora, MAKE_SEND, 8);
    println!("entrar com fila: {:?}", port_insert_member(fora, conjunto));
    println!("em dois: {:?}", port_insert_member(fora, outro));
    println!(
        "por um: {}, pelo outro: {:?}",
        pegar(outro, 0, CABEM).1.id,
        pegar(conjunto, 0, CABEM).0
    );
    mandar(fora, MAKE_SEND, 9);
    println!("sair: {:?}", port_extract_member(fora, conjunto));
    println!("já não chega: {:?}", pegar(conjunto, 0, CABEM).0);
    println!("no outro, sim: {}", pegar(outro, 0, CABEM).1.id);

    println!("enviar para um conjunto: {:?}", mandar(conjunto, MAKE_SEND, 10));
    println!("largar o conjunto: {:?}", port_deallocate(conjunto));
    println!("não existe mais: {:?}", pegar(conjunto, 0, CABEM).0);
    mandar(a, MAKE_SEND, 11);
    println!("as portas continuam: {}", pegar(a, 0, CABEM).1.id);

    println!("encerrar uma que está no outro: {:?}", port_mod_refs(fora, RECEBER, -1));
    println!("o outro continua: {:?}", pegar(outro, 0, CABEM).0);
    println!("não é uma porta: {:?}", port_mod_refs(outro, RECEBER, -1));
    println!("nem há dois: {:?}", port_mod_refs(outro, CONJUNTO, 1));
    println!("encerrar: {:?}", port_mod_refs(outro, CONJUNTO, -1));
    println!("não existe mais: {:?}", port_mod_refs(outro, CONJUNTO, 0));

    // Quem vier a ocupar o lugar do conjunto não herda as portas dele.
    let velho = port_allocate(CONJUNTO).unwrap();
    port_insert_member(a, velho);
    port_mod_refs(velho, CONJUNTO, -1);
    let novas = [(); 20].map(|()| port_allocate(CONJUNTO).unwrap());
    mandar(a, MAKE_SEND, 12);
    let algum = novas.iter().any(|&nova| pegar(nova, 0, CABEM).0 == OK);
    println!("algum conjunto novo recebeu: {algum}");
    0
}
