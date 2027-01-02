//! mach_msg: uma tarefa que conversa consigo mesma, para ver as regras.
#![no_std]
#![no_main]

use programas::mach::{direito::*, modo::*, opcao, *};
use programas::{Argumentos, println};

programas::principal!(principal);

#[derive(Default)]
#[repr(C)]
struct Carta {
    cabecalho: Cabecalho,
    texto: [u32; 4],
    espaco: [u32; 8],
}

const TAMANHO: u32 = 24 + 16;
const CABEM: u32 = size_of::<Carta>() as u32;

// SAFETY: só tem números.
unsafe impl Mensagem for Carta {}

fn carta(remota: Porta, local: Porta, modos: u32, id: u32) -> Carta {
    let cabecalho = Cabecalho { bits: modos, remota, local, id, ..Default::default() };
    Carta { cabecalho, texto: [id, 2, 3, 4], espaco: [0xaaaa_aaaa; 8] }
}

fn mandar(carta: &mut Carta, opcoes: u32, prazo: u32) -> Codigo {
    // SAFETY: a carta tem mais do que `TAMANHO` bytes.
    unsafe { mach_msg(&mut carta.cabecalho, opcao::ENVIAR | opcoes, TAMANHO, 0, 0, prazo) }
}

/// Recebe uma mensagem. Sem prazo pedido, espera bastante, mas não para sempre:
/// se algo der errado, o teste precisa terminar e mostrar onde.
fn pegar(porta: Porta, opcoes: u32, cabem: u32, prazo: u32) -> (Codigo, Carta) {
    const BASTANTE: u32 = 2000;
    let mut c = carta(0, 0, 0, 0);
    let prazo = if opcoes & opcao::PRAZO_PARA_RECEBER != 0 { prazo } else { BASTANTE };
    let opcoes = opcoes | opcao::RECEBER | opcao::PRAZO_PARA_RECEBER;
    // SAFETY: quem chama pede no máximo `CABEM`.
    let codigo = unsafe { mach_msg(&mut c.cabecalho, opcoes, 0, cabem, porta, prazo) };
    (codigo, c)
}

/// Um direito de enviar uma vez para `porta`, que chega como chegaria o de
/// responder a um pedido.
fn uma_vez(porta: Porta) -> Porta {
    let meio = mach_reply_port();
    mandar(&mut carta(meio, porta, bits(MAKE_SEND, MAKE_SEND_ONCE), 0), 0, 0);
    let direito = pegar(meio, 0, CABEM, 0).1.cabecalho.remota;
    port_mod_refs(meio, RECEBER, -1);
    direito
}

fn principal(_: Argumentos) -> u8 {
    let porta = port_allocate(RECEBER).unwrap();
    let resposta = mach_reply_port();
    let sem_esperar = opcao::PRAZO_PARA_RECEBER;

    println!("nada na fila: {:?}", pegar(porta, sem_esperar, CABEM, 0).0);
    println!("esperar 30 ms: {:?}", pegar(porta, sem_esperar, CABEM, 30).0);

    println!(
        "enviar: {:?}",
        mandar(&mut carta(porta, resposta, bits(MAKE_SEND, MAKE_SEND_ONCE), 7), 0, 0)
    );
    let (codigo, c) = pegar(porta, 0, CABEM, 0);
    let h = c.cabecalho;
    println!("receber: {codigo:?}, bits {:#x}, {} bytes, id {}", h.bits, h.tamanho, h.id);
    println!("chegou por ela: {}, texto {:?}", h.local == porta, c.texto);
    println!("rabicho: {:?}, depois dele {:#x}", &c.espaco[..2], c.espaco[2]);
    println!("o direito de responder tem nome próprio: {}", h.remota != resposta && h.remota != 0);

    // Um direito de uma vez só vale uma vez.
    println!("responder: {:?}", mandar(&mut carta(h.remota, 0, bits(MOVE_SEND_ONCE, 0), 8), 0, 0));
    println!("de novo: {:?}", mandar(&mut carta(h.remota, 0, bits(MOVE_SEND_ONCE, 0), 9), 0, 0));
    let (codigo, c) = pegar(resposta, 0, CABEM, 0);
    println!("a resposta: {codigo:?}, bits {:#x}, id {}", c.cabecalho.bits, c.cabecalho.id);
    println!("sem volta: {}", c.cabecalho.remota);

    // Largar o direito sem usar avisa quem esperava.
    mandar(&mut carta(porta, resposta, bits(MAKE_SEND, MAKE_SEND_ONCE), 10), 0, 0);
    let para_responder = pegar(porta, 0, CABEM, 0).1.cabecalho.remota;
    println!("largar sem responder: {:?}", port_deallocate(para_responder));
    let (codigo, c) = pegar(resposta, 0, CABEM, 0);
    println!("o aviso: {codigo:?}, id {}, {} bytes", c.cabecalho.id, c.cabecalho.tamanho);

    // O aviso chega no lugar dele na fila, não antes nem depois.
    for id in [60, 61, 62] {
        mandar(&mut carta(porta, 0, bits(MAKE_SEND, 0), id), 0, 0);
        port_deallocate(uma_vez(porta));
    }
    let ids = [(); 6].map(|()| pegar(porta, 0, CABEM, 0).1.cabecalho.id);
    println!("avisos e mensagens: {ids:?}");

    // Se a resposta já não tem quem a receba, o nome que chega é "morta".
    let breve = mach_reply_port();
    mandar(&mut carta(porta, breve, bits(MAKE_SEND, MAKE_SEND_ONCE), 11), 0, 0);
    port_mod_refs(breve, RECEBER, -1);
    let c = pegar(porta, 0, CABEM, 0).1;
    println!("resposta morta: {:#x}, bits {:#x}", c.cabecalho.remota, c.cabecalho.bits);

    fila(porta);
    nao_coube(porta, resposta);
    corpo(porta);
    recusas(porta);
    0
}

/// Quantos direitos de enviar temos nesta porta? Depois de contar, nenhum.
fn envios(porta: Porta) -> usize {
    (0..).take_while(|_| port_mod_refs(porta, ENVIAR, -1) == OK).count()
}

/// A fila tem limite e respeita a ordem.
fn fila(porta: Porta) {
    let mut cabem = 0;
    let (erro, devolvida) = loop {
        let mut c = carta(porta, 0, bits(MAKE_SEND, 0), 20 + cabem);
        match mandar(&mut c, opcao::PRAZO_PARA_ENVIAR, 10) {
            OK => cabem += 1,
            erro => break (erro, c.cabecalho),
        }
    };
    println!("couberam {cabem}, depois {erro:?}");
    // A que não entrou volta para nós, com o direito que já tínhamos criado.
    println!("devolvida: bits {:#x}, para ela: {}", devolvida.bits, devolvida.remota == porta);
    println!("direitos de enviar: {}", envios(porta));
    // Uma resposta nunca espera: o direito de uma vez já garantiu o lugar.
    println!(
        "com a fila cheia: {:?}",
        mandar(&mut carta(porta, 0, bits(MAKE_SEND_ONCE, 0), 25), 0, 0)
    );
    let na_ordem = (0..=cabem).all(|i| pegar(porta, 0, CABEM, 0).1.cabecalho.id == 20 + i);
    println!("na ordem: {na_ordem}");
}

fn nao_coube(porta: Porta, resposta: Porta) {
    let sem_esperar = opcao::PRAZO_PARA_RECEBER;
    mandar(&mut carta(porta, resposta, bits(MAKE_SEND, MAKE_SEND_ONCE), 30), 0, 0);
    let (codigo, c) = pegar(porta, opcao::SE_NAO_COUBER_DEIXAR, 32, 0);
    println!("não coube: {codigo:?}, precisa de {}", c.cabecalho.tamanho);
    println!("continua lá: {:?}", pegar(porta, opcao::SE_NAO_COUBER_DEIXAR, 8, 0).0);
    println!("direitos de enviar: {}", envios(porta));

    let (codigo, c) = pegar(porta, 0, TAMANHO, 0);
    let h = c.cabecalho;
    println!("sem lugar para o rabicho: {codigo:?}, bits {:#x}, {} bytes", h.bits, h.tamanho);
    println!("remota {}, por ela: {}, id {}", h.remota, h.local == porta, h.id);
    println!("depois do cabeçalho: {:x?}", c.texto);
    println!("dessa vez se perdeu: {:?}", pegar(porta, sem_esperar, CABEM, 0).0);
    println!(
        "e quem esperava foi avisado: {}",
        pegar(resposta, sem_esperar, CABEM, 0).1.cabecalho.id
    );
    println!("direitos de enviar: {}", envios(porta));

    mandar(&mut carta(porta, 0, bits(MAKE_SEND, 0), 31), 0, 0);
    println!("nem o cabeçalho: {:?}", pegar(porta, 0, 8, 0).0);
    println!("perdida também: {:?}", pegar(porta, sem_esperar, CABEM, 0).0);
    println!("direitos de enviar: {}", envios(porta));
}

/// Mensagens com portas dentro.
fn corpo(porta: Porta) {
    let complexa = |quantas, dentro: PortaNoCorpo| {
        let mut c = carta(porta, 0, COMPLEXA | bits(MAKE_SEND, 0), 50);
        c.texto[0] = quantas;
        // SAFETY: o descritor tem 12 bytes, os que faltam para encher o texto.
        unsafe { (&raw mut c.texto[1]).cast::<PortaNoCorpo>().write(dentro) };
        mandar(&mut c, 0, 0)
    };
    let modo = |c: &Carta| c.texto[3] >> 16;
    let outra = port_allocate(RECEBER).unwrap();

    println!("uma porta: {:?}", complexa(1, PortaNoCorpo::nova(outra, MAKE_SEND)));
    let c = pegar(porta, 0, CABEM, 0).1;
    println!("bits {:#x}, {} bytes, modo {}", c.cabecalho.bits, c.cabecalho.tamanho, modo(&c));
    // Já conhecíamos a porta, então o direito vem com o nome que ela tem aqui.
    println!("o mesmo nome: {}, direitos: {}", c.texto[1] == outra, envios(outra));

    println!("só para uma vez: {:?}", complexa(1, PortaNoCorpo::nova(outra, MAKE_SEND_ONCE)));
    let c = pegar(porta, 0, CABEM, 0).1;
    println!("outro nome: {}, modo {}", c.texto[1] != outra, modo(&c));

    println!("porta nenhuma: {:?}", complexa(1, PortaNoCorpo::nova(0, COPY_SEND)));
    let c = pegar(porta, 0, CABEM, 0).1;
    println!("chegou: {}, modo {}", c.texto[1], modo(&c));

    println!("porta que morre no caminho: {:?}", complexa(1, PortaNoCorpo::nova(outra, MAKE_SEND)));
    port_mod_refs(outra, RECEBER, -1);
    println!("chegou: {:#x}", pegar(porta, 0, CABEM, 0).1.texto[1]);

    // Um nome que já estava morto também pode ser enviado, e chega morto.
    let breve = port_allocate(RECEBER).unwrap();
    port_insert_right(breve, breve, MAKE_SEND);
    port_mod_refs(breve, RECEBER, -1);
    println!("nome morto: {:?}", complexa(1, PortaNoCorpo::nova(breve, COPY_SEND)));
    println!("chegou: {:#x}", pegar(porta, 0, CABEM, 0).1.texto[1]);
    let modos = bits(MAKE_SEND, COPY_SEND);
    println!("responder a um morto: {:?}", mandar(&mut carta(porta, breve, modos, 51), 0, 0));
    println!("largá-lo: {:?}", port_deallocate(breve));

    println!("sem portas: {:?}", complexa(0, PortaNoCorpo::nova(1, 2)));
    println!("chegou: {:x?}", &pegar(porta, 0, CABEM, 0).1.texto[..3]);
    println!("menos do que diz: {:?}", complexa(2, PortaNoCorpo::nova(0, COPY_SEND)));
    println!("porta que não existe: {:?}", complexa(1, PortaNoCorpo::nova(0x7f03, COPY_SEND)));
    println!("modo que não existe: {:?}", complexa(1, PortaNoCorpo::nova(porta, 77)));
    println!("nada disso chegou: {:?}", pegar(porta, opcao::PRAZO_PARA_RECEBER, CABEM, 0).0);

    // Uma porta pode ir dentro de uma mensagem para ela mesma.
    println!("para ela mesma: {:?}", complexa(1, PortaNoCorpo::nova(porta, MAKE_SEND)));
    pegar(porta, 0, CABEM, 0);
    println!("direitos de enviar: {}", envios(porta));
}

fn recusas(porta: Porta) {
    let sem_esperar = opcao::PRAZO_PARA_RECEBER;
    let para_enviar = bits(MAKE_SEND, 0);
    println!("destino nenhum: {:?}", mandar(&mut carta(0, 0, para_enviar, 1), 0, 0));
    println!("destino que não existe: {:?}", mandar(&mut carta(0x7f03, 0, para_enviar, 1), 0, 0));
    println!("sem dizer como: {:?}", mandar(&mut carta(porta, 0, 0, 1), 0, 0));
    println!("sem o direito: {:?}", mandar(&mut carta(porta, 0, bits(COPY_SEND, 0), 1), 0, 0));
    let com_resposta = bits(MAKE_SEND, COPY_SEND);
    println!("resposta ruim: {:?}", mandar(&mut carta(porta, 0x7f03, com_resposta, 1), 0, 0));
    // Uma recusa dessas não pode gastar os direitos de quem enviou.
    port_insert_right(porta, porta, MAKE_SEND);
    let modos = bits(MOVE_SEND, COPY_SEND);
    println!("mover, com resposta ruim: {:?}", mandar(&mut carta(porta, 0x7f03, modos, 1), 0, 0));
    println!("direitos de enviar: {}", envios(porta));
    let direito = uma_vez(porta);
    let modos = bits(MOVE_SEND_ONCE, MOVE_SEND_ONCE);
    println!("usar duas vezes: {:?}", mandar(&mut carta(direito, direito, modos, 1), 0, 0));
    println!("largar o que sobrou: {:?}", port_deallocate(direito));
    println!("o aviso: {}", pegar(porta, sem_esperar, CABEM, 0).1.cabecalho.id);
    println!("resposta sem modo: {:?}", mandar(&mut carta(porta, porta, para_enviar, 1), 0, 0));
    println!("bits demais: {:?}", mandar(&mut carta(porta, 0, para_enviar | 1 << 24, 41), 0, 0));
    let c = pegar(porta, 0, CABEM, 0).1;
    println!("chegou: bits {:#x}, id {}", c.cabecalho.bits, c.cabecalho.id);
    println!("receber de ninguém: {:?}", pegar(0x7f03, 0, CABEM, 0).0);
    // SAFETY: tamanhos e endereços errados de propósito; o kernel os recusa.
    unsafe {
        let mut inteira = carta(porta, 0, para_enviar, 1);
        let h = &raw mut inteira.cabecalho;
        println!("menor que o cabeçalho: {:?}", mach_msg(h, opcao::ENVIAR, 20, 0, 0, 0));
        println!("tamanho quebrado: {:?}", mach_msg(h, opcao::ENVIAR, 26, 0, 0, 0));
        println!("de lugar nenhum: {:?}", mach_msg(0x10 as _, opcao::ENVIAR, 40, 0, 0, 0));
        println!("nem enviar nem receber: {:?}", mach_msg(h, 0, 40, 40, porta, 0));
        mandar(&mut carta(porta, 0, para_enviar, 40), 0, 0);
        println!(
            "para lugar nenhum: {:?}",
            mach_msg(0x10 as _, opcao::RECEBER, 0, CABEM, porta, 0)
        );
        println!("e se perdeu: {:?}", pegar(porta, sem_esperar, CABEM, 0).0);
    }

    // O kernel também recebe mensagens, e responde ao que não entende.
    let resposta = mach_reply_port();
    let modos = bits(COPY_SEND, MAKE_SEND_ONCE);
    println!("pedido estranho: {:?}", mandar(&mut carta(task_self(), resposta, modos, 9999), 0, 0));
    let c = pegar(resposta, 0, CABEM, 0).1;
    println!("id {}, {} bytes, código {}", c.cabecalho.id, c.cabecalho.tamanho, c.texto[2] as i32);
    println!(
        "sem querer resposta: {:?}",
        mandar(&mut carta(task_self(), 0, bits(COPY_SEND, 0), 9999), 0, 0)
    );

    port_insert_right(porta, porta, MAKE_SEND);
    port_mod_refs(porta, RECEBER, -1);
    println!(
        "quem recebia desistiu: {:?}",
        mandar(&mut carta(porta, 0, bits(COPY_SEND, 0), 1), 0, 0)
    );
}
