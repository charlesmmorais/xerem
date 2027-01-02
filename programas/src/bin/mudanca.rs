//! Portas que mudam de dono, com a fila e tudo.
#![no_std]
#![no_main]

use programas::mach::{direito::*, modo::*, opcao, *};
use programas::{Argumentos, Lado, QUALQUER, fork, println, sair, wait4};

programas::principal!(principal);

#[derive(Default)]
#[repr(C)]
struct Caixote {
    cabecalho: Cabecalho,
    quantas: u32,
    portas: [PortaNoCorpo; 2],
    rabicho: [u32; 2],
}

// SAFETY: só tem números.
unsafe impl Mensagem for Caixote {}

fn mandar(destino: Porta, modo_do_destino: u32, id: u32, portas: &[(Porta, u32)]) -> Codigo {
    let mut c = Caixote { quantas: portas.len() as u32, ..Default::default() };
    c.cabecalho =
        Cabecalho { bits: bits(modo_do_destino, 0), remota: destino, id, ..Default::default() };
    if !portas.is_empty() {
        c.cabecalho.bits |= COMPLEXA;
    }
    for (lugar, &(nome, modo)) in c.portas.iter_mut().zip(portas) {
        *lugar = PortaNoCorpo::nova(nome, modo);
    }
    enviar(&mut c)
}

/// Espera bastante por algo que deve chegar. Não para sempre: se algo der
/// errado, o teste precisa terminar e mostrar onde.
fn pegar(porta: Porta) -> (Codigo, Caixote) {
    esperar(porta, 5000)
}

fn esperar(porta: Porta, prazo: u32) -> (Codigo, Caixote) {
    let mut c = Caixote::default();
    let opcoes = opcao::RECEBER | opcao::PRAZO_PARA_RECEBER;
    let cabem = size_of::<Caixote>() as u32;
    // SAFETY: o tamanho é o do caixote.
    let codigo = unsafe { mach_msg(&mut c.cabecalho, opcoes, 0, cabem, porta, prazo) };
    (codigo, c)
}

fn principal(_: Argumentos) -> u8 {
    let correio = port_allocate(RECEBER).unwrap();
    comigo(correio);
    com_o_filho(correio);
    devolvida(correio);
    em_circulo();
    0
}

fn comigo(correio: Porta) {
    let porta = port_allocate(RECEBER).unwrap();
    mandar(porta, MAKE_SEND, 1, &[]);
    println!("sem ter o direito: {:?}", mandar(correio, MAKE_SEND, 0, &[(0x7f03, MOVE_RECEIVE)]));
    println!("no cabeçalho: {:?}", mandar(porta, MOVE_RECEIVE, 0, &[]));
    println!("mandar: {:?}", mandar(correio, MAKE_SEND, 0, &[(porta, MOVE_RECEIVE)]));
    println!("já não recebo: {:?}", pegar(porta).0);
    println!("nem tenho o nome: {:?}", port_mod_refs(porta, RECEBER, 0));
    let (codigo, c) = pegar(correio);
    println!("chegou: {codigo:?}, modo {}", c.portas[0].modo());
    let porta = c.portas[0].nome;
    println!("com a fila intacta: {}", pegar(porta).1.cabecalho.id);

    // Com um direito de enviar, o nome fica, e quem envia nem percebe.
    port_insert_right(porta, porta, MAKE_SEND);
    mandar(correio, MAKE_SEND, 0, &[(porta, MOVE_RECEIVE)]);
    println!("enviar durante a viagem: {:?}", mandar(porta, COPY_SEND, 2, &[]));
    println!("receber durante a viagem: {:?}", pegar(porta).0);
    let c = pegar(correio).1;
    println!("volta com o mesmo nome: {}", c.portas[0].nome == porta);
    println!("e a mensagem: {}", pegar(porta).1.cabecalho.id);

    println!(
        "duas vezes na mesma: {:?}",
        mandar(correio, MAKE_SEND, 0, &[(porta, MOVE_RECEIVE), (porta, MOVE_RECEIVE)])
    );
    println!("perdeu-se: {:?}", mandar(porta, COPY_SEND, 0, &[]));
    println!("é um nome morto: {:?}", port_deallocate(porta));

    // Um conjunto não acompanha a porta.
    let (porta, conjunto) = (port_allocate(RECEBER).unwrap(), port_allocate(CONJUNTO).unwrap());
    port_insert_right(porta, porta, MAKE_SEND);
    port_insert_member(porta, conjunto);
    mandar(correio, MAKE_SEND, 0, &[(porta, MOVE_RECEIVE)]);
    pegar(correio);
    mandar(porta, COPY_SEND, 3, &[]);
    println!("no conjunto antigo: {:?}", esperar(conjunto, 0).0);
    println!("na porta: {}", pegar(porta).1.cabecalho.id);
    println!("como bootstrap: {:?}", bootstrap::trocar(porta, MOVE_RECEIVE));
}

/// O pai cria a porta, e o filho passa a ser quem atende.
fn com_o_filho(correio: Porta) {
    bootstrap::trocar(correio, MAKE_SEND);
    if let Lado::Filho = fork().unwrap() {
        let caminho = port_allocate(RECEBER).unwrap();
        mandar(bootstrap::ler().unwrap(), COPY_SEND, 0, &[(caminho, MAKE_SEND)]);
        let porta = pegar(caminho).1.portas[0].nome;
        println!("filho: esperava por mim: {}", pegar(porta).1.cabecalho.id);
        println!("filho: e depois: {}", pegar(porta).1.cabecalho.id);
        sair(0);
    }
    let caminho = pegar(correio).1.portas[0].nome;
    let servico = port_allocate(RECEBER).unwrap();
    port_insert_right(servico, servico, MAKE_SEND);
    mandar(servico, COPY_SEND, 10, &[]);
    mandar(caminho, COPY_SEND, 0, &[(servico, MOVE_RECEIVE)]);
    let codigo = mandar(servico, COPY_SEND, 11, &[]);
    wait4(QUALQUER, 0).unwrap();
    println!("pai: enviar para a mesma porta: {codigo:?}");
    println!("pai: o filho morreu, e a porta com ele: {:?}", mandar(servico, COPY_SEND, 12, &[]));
    port_deallocate(servico);
}

/// Com o aviso pedido, a porta não morre com quem a atendia: ela volta.
fn devolvida(correio: Porta) {
    println!("aviso de quem não existe: {:?}", pedir_de_volta(0x7f03, correio));
    println!("aviso de porta nenhuma: {:?}", pedir_de_volta(0, correio));
    println!(
        "para quem não existe: {:?}",
        pedir_aviso(correio, PORTA_DEVOLVIDA, 0x7f03, MAKE_SEND_ONCE)
    );
    println!("com o modo errado: {:?}", pedir_aviso(correio, PORTA_DEVOLVIDA, correio, MAKE_SEND));
    println!("aviso que não existe: {:?}", pedir_aviso(correio, 99, correio, MAKE_SEND_ONCE));
    // SAFETY: a contagem e o endereço são ruins de propósito. O kernel os recusa.
    unsafe {
        let pedir = |porta, contagem, lugar| {
            pedir_aviso_em(porta, PORTA_DEVOLVIDA, contagem, correio, MAKE_SEND_ONCE, lugar)
        };
        println!("com uma contagem: {:?}", pedir(correio, 1, &mut 0));
        let porta = port_allocate(RECEBER).unwrap();
        println!("sem lugar para o anterior: {:?}", pedir(porta, 0, 0x10 as _));
        println!("mas o pedido valeu: {:?}", port_mod_refs(porta, RECEBER, -1));
        println!("voltou: {}", pegar(correio).1.cabecalho.id == PORTA_DEVOLVIDA);
    }
    // Cada pedido recusado gastou um direito de responder, e o correio soube.
    let avisos = (0..).take_while(|_| esperar(correio, 0).1.cabecalho.id == 71).count();
    println!("avisos dos pedidos recusados: {avisos}");

    let servico = port_allocate(RECEBER).unwrap();
    port_insert_right(servico, servico, MAKE_SEND);
    println!("pedir de volta: {:?}", pedir_de_volta(servico, correio));
    if let Lado::Filho = fork().unwrap() {
        let caminho = port_allocate(RECEBER).unwrap();
        mandar(bootstrap::ler().unwrap(), COPY_SEND, 0, &[(caminho, MAKE_SEND)]);
        let porta = pegar(caminho).1.portas[0].nome;
        println!("filho: atendi: {}", pegar(porta).1.cabecalho.id);
        sair(0); // e a outra mensagem fica na fila
    }
    let caminho = pegar(correio).1.portas[0].nome;
    mandar(servico, COPY_SEND, 20, &[]);
    mandar(servico, COPY_SEND, 21, &[]);
    let codigo = mandar(caminho, MOVE_SEND, 0, &[(servico, MOVE_RECEIVE)]);
    wait4(QUALQUER, 0).unwrap();
    println!("entregar: {codigo:?}");

    let (codigo, c) = pegar(correio);
    let h = c.cabecalho;
    println!("voltou: {codigo:?}, id {}, bits {:#x}, {} bytes", h.id, h.bits, h.tamanho);
    println!("modo {}, o mesmo nome: {}", c.portas[0].modo(), c.portas[0].nome == servico);
    println!("ninguém atendeu esta: {}", pegar(servico).1.cabecalho.id);

    // O pedido vale para uma vez só.
    println!("descartar de novo: {:?}", port_mod_refs(servico, RECEBER, -1));
    println!("não volta: {:?}", esperar(correio, 0).0);
    println!("morreu: {:?}", mandar(servico, COPY_SEND, 22, &[]));

    // Também volta se quem descarta é quem pediu, ou se ela estava na fila.
    let servico = port_allocate(RECEBER).unwrap();
    pedir_de_volta(servico, correio);
    port_mod_refs(servico, RECEBER, -1);
    let servico = pegar(correio).1.portas[0].nome;
    pedir_de_volta(servico, correio);
    let fila = port_allocate(RECEBER).unwrap();
    mandar(fila, MAKE_SEND, 0, &[(servico, MOVE_RECEIVE)]);
    println!("descartar a fila com ela dentro: {:?}", port_mod_refs(fila, RECEBER, -1));
    let (codigo, c) = pegar(correio);
    println!("voltou: {codigo:?}, id {}", c.cabecalho.id);

    // Se ninguém pode receber o aviso, ela morre de verdade.
    let servico = c.portas[0].nome;
    port_insert_right(servico, servico, MAKE_SEND);
    let surda = port_allocate(RECEBER).unwrap();
    pedir_de_volta(servico, surda);
    port_mod_refs(surda, RECEBER, -1);
    port_mod_refs(servico, RECEBER, -1);
    println!("sem quem a receba: {:?}", mandar(servico, COPY_SEND, 23, &[]));
}

/// Uma porta na fila dela mesma nunca mais seria alcançada.
fn em_circulo() {
    let a = port_allocate(RECEBER).unwrap();
    port_insert_right(a, a, MAKE_SEND);
    println!("para si mesma: {:?}", mandar(a, COPY_SEND, 0, &[(a, MOVE_RECEIVE)]));
    println!("o kernel a encerrou: {:?}", mandar(a, COPY_SEND, 0, &[]));

    let [a, b, c] = [(); 3].map(|()| {
        let porta = port_allocate(RECEBER).unwrap();
        port_insert_right(porta, porta, MAKE_SEND);
        porta
    });
    println!("a dentro de b: {:?}", mandar(b, COPY_SEND, 0, &[(a, MOVE_RECEIVE)]));
    println!("b dentro de c: {:?}", mandar(c, COPY_SEND, 0, &[(b, MOVE_RECEIVE)]));
    println!("c dentro de a: {:?}", mandar(a, COPY_SEND, 0, &[(c, MOVE_RECEIVE)]));
    for porta in [a, b, c] {
        println!("sobrou: {:?}", mandar(porta, COPY_SEND, 0, &[]));
    }

    // Depois que a viagem acaba, não há mais círculo.
    let [a, b] = [(); 2].map(|()| port_allocate(RECEBER).unwrap());
    mandar(b, MAKE_SEND, 0, &[(a, MOVE_RECEIVE)]);
    let a = pegar(b).1.portas[0].nome;
    println!(
        "a foi e voltou de b, e b vai em a: {:?}",
        mandar(a, MAKE_SEND, 0, &[(b, MOVE_RECEIVE)])
    );
    let b = pegar(a).1.portas[0].nome;
    println!("b chegou: {:?}", mandar(b, MAKE_SEND, 0, &[]));

    // Uma dentro da outra, muitas vezes. Ao descartar a de fora, caem todas.
    let primeira = port_allocate(RECEBER).unwrap();
    port_insert_right(primeira, primeira, MAKE_SEND);
    let mut atual = primeira;
    for _ in 0..90 {
        let fora = port_allocate(RECEBER).unwrap();
        mandar(fora, MAKE_SEND, 0, &[(atual, MOVE_RECEIVE)]);
        atual = fora;
    }
    println!("a mais funda ainda vive: {:?}", mandar(primeira, COPY_SEND, 0, &[]));
    println!("descartar a de fora: {:?}", port_mod_refs(atual, RECEBER, -1));
    println!("e agora: {:?}", mandar(primeira, COPY_SEND, 0, &[]));

    // O aviso também é uma mensagem, e pode fechar um círculo.
    let [a, b] = [(); 2].map(|()| {
        let porta = port_allocate(RECEBER).unwrap();
        port_insert_right(porta, porta, MAKE_SEND);
        porta
    });
    pedir_de_volta(a, b);
    mandar(a, COPY_SEND, 0, &[(b, MOVE_RECEIVE)]);
    println!("a volta para b, que está em a: {:?}", port_mod_refs(a, RECEBER, -1));
    println!("sobrou: {:?} {:?}", mandar(a, COPY_SEND, 0, &[]), mandar(b, COPY_SEND, 0, &[]));
}
