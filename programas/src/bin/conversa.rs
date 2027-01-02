//! Duas tarefas que conversam por mensagens, e uma que morre sem responder.
#![no_std]
#![no_main]

use core::ptr::null;
use programas::mach::{direito::*, modo::*, opcao, *};
use programas::{
    Argumentos, Lado, QUALQUER, close, execve, fork, pipe, println, read, sair, wait4,
};

programas::principal!(principal);

/// Serve para o pedido e para a resposta.
#[derive(Default)]
#[repr(C)]
struct Conta {
    cabecalho: Cabecalho,
    numeros: [u32; 2],
    rabicho: [u32; 2],
}

#[derive(Default)]
#[repr(C)]
struct Apresentacao {
    cabecalho: Cabecalho,
    quantas: u32,
    porta: PortaNoCorpo,
    rabicho: [u32; 2],
}

// SAFETY: as duas só têm números.
unsafe impl Mensagem for Conta {}
// SAFETY: a mesma coisa.
unsafe impl Mensagem for Apresentacao {}

const SOMAR: u32 = 100;

fn principal(argumentos: Argumentos) -> u8 {
    if argumentos.quantos() > 1 {
        // Somos outro programa, depois do execve. A porta continua conosco.
        let antiga = argumentos.iter().nth(1).unwrap().to_bytes();
        let antiga = antiga.iter().fold(0, |nome, letra| nome << 4 | (letra - b'a') as Porta);
        println!("cliente novo: a porta antiga: {:?}", port_deallocate(antiga));
        println!("cliente novo: 20 + 22 = {:?}", somar(bootstrap::ler().unwrap(), 20, 22));
        return 0;
    }
    println!("bootstrap nenhuma: {:?}", bootstrap::trocar(0, COPY_SEND));
    println!("agora é: {:?}", bootstrap::ler());
    println!("uma que não existe: {:?}", bootstrap::trocar(0x7f03, COPY_SEND));
    let servico = port_allocate(RECEBER).unwrap();
    println!("oferecer o serviço: {:?}", bootstrap::trocar(servico, MAKE_SEND));
    somas(servico);
    apresentar(servico);
    sem_resposta(servico);
    emprestar_a_tarefa(servico);
    fila_cheia(servico);
    0
}

/// Um servidor de somas, com dois clientes: uma cópia nossa e outro programa.
fn somas(servico: Porta) {
    if let Lado::Filho = fork().unwrap() {
        println!("o filho não herda portas: {:?}", port_deallocate(servico));
        let servico = bootstrap::ler().unwrap();
        println!("mas acha o serviço: {}", bootstrap::ler() == Ok(servico));
        for (a, b) in [(1, 2), (40, 2), (u32::MAX, 1)] {
            println!("cliente: {a} + {b} = {:?}", somar(servico, a, b));
        }
        // O outro programa recebe o nome de uma porta nossa, escrito com letras.
        let porta = port_allocate(RECEBER).unwrap();
        let mut nome = [0; 9];
        for (i, letra) in nome[..8].iter_mut().enumerate() {
            *letra = b'a' + (porta >> (28 - 4 * i) & 15) as u8;
        }
        let eu = c"/xerem/conversa".as_ptr();
        // SAFETY: a lista e os textos terminam em nulo.
        unsafe { execve(eu, [eu, nome.as_ptr().cast(), null()].as_ptr()) };
        sair(100);
    }
    for _ in 0..4 {
        let mut pedido = Conta::default();
        assert_eq!(receber(servico, &mut pedido), OK);
        assert_eq!(pedido.cabecalho.id, SOMAR);
        let [a, b] = pedido.numeros;
        let mut resposta = Conta {
            cabecalho: Cabecalho {
                bits: bits(MOVE_SEND_ONCE, 0),
                remota: pedido.cabecalho.remota,
                id: SOMAR + 1,
                ..Default::default()
            },
            numeros: [a.wrapping_add(b), 0],
            ..Default::default()
        };
        assert_eq!(enviar(&mut resposta), OK);
    }
    println!("cliente terminou: {:#x}", wait4(QUALQUER, 0).unwrap().1.0);
}

fn somar(servico: Porta, a: u32, b: u32) -> Result<u32, Codigo> {
    let porta = mach_reply_port();
    let mut conta = Conta { numeros: [a, b], ..Default::default() };
    conta.cabecalho = Cabecalho {
        bits: bits(COPY_SEND, MAKE_SEND_ONCE),
        remota: servico,
        local: porta,
        id: SOMAR,
        ..Default::default()
    };
    let codigo = match enviar(&mut conta) {
        OK => receber(porta, &mut conta),
        erro => erro,
    };
    port_mod_refs(porta, RECEBER, -1);
    if codigo == OK { Ok(conta.numeros[0]) } else { Err(codigo) }
}

/// Cria um filho que nos manda, dentro de uma mensagem, o direito de falar com
/// uma porta dele. Devolve esse direito.
fn filho_com_porta(servico: Porta, filho: impl FnOnce(Porta)) -> Porta {
    filho_que_manda(servico, || (port_allocate(RECEBER).unwrap(), MAKE_SEND), filho)
}

fn filho_que_manda(
    servico: Porta,
    o_que: impl FnOnce() -> (Porta, u32),
    filho: impl FnOnce(Porta),
) -> Porta {
    if let Lado::Filho = fork().unwrap() {
        let (minha, modo) = o_que();
        let mut ola = Apresentacao { quantas: 1, ..Default::default() };
        ola.cabecalho.bits = COMPLEXA | bits(COPY_SEND, 0);
        ola.cabecalho.remota = bootstrap::ler().unwrap();
        ola.porta = PortaNoCorpo::nova(minha, modo);
        assert_eq!(enviar(&mut ola), OK);
        filho(minha);
        sair(0);
    }
    let mut ola = Apresentacao::default();
    assert_eq!(receber(servico, &mut ola), OK);
    let Apresentacao { cabecalho, quantas, porta, .. } = ola;
    println!("bits {:#x}, {} bytes, {quantas} porta", cabecalho.bits, cabecalho.tamanho);
    println!("direito recebido: {}", porta.modo());
    porta.nome
}

fn apresentar(servico: Porta) {
    let porta = filho_com_porta(servico, |minha| {
        let mut conta = Conta::default();
        assert_eq!(receber(minha, &mut conta), OK);
        println!("filho: recebi {:?} direto", conta.numeros);
    });
    let mut conta = Conta { numeros: [5, 6], ..Default::default() };
    conta.cabecalho.bits = bits(MOVE_SEND, 0);
    conta.cabecalho.remota = porta;
    let codigo = enviar(&mut conta);
    wait4(QUALQUER, 0).unwrap();
    println!("pai: enviar ao filho: {codigo:?}");
    println!("o direito foi junto: {:?}", port_deallocate(porta));
}

/// Quem espera a resposta de um processo que morreu não espera para sempre.
fn sem_resposta(servico: Porta) {
    let (leitura, escrita) = pipe().unwrap();
    let porta = filho_com_porta(servico, |_| {
        close(escrita).unwrap();
        read(leitura, &mut [0]).unwrap(); // termina com o nosso pedido na fila
    });
    let resposta = mach_reply_port();
    let mut conta = Conta::default();
    conta.cabecalho.bits = bits(COPY_SEND, MAKE_SEND_ONCE);
    conta.cabecalho.remota = porta;
    conta.cabecalho.local = resposta;
    println!("pedir: {:?}", enviar(&mut conta));
    close(escrita).unwrap();
    println!("esperar: {:?}, id {}", receber(resposta, &mut conta), conta.cabecalho.id);
    wait4(QUALQUER, 0).unwrap();

    conta.cabecalho = Cabecalho { bits: bits(COPY_SEND, 0), remota: porta, ..Default::default() };
    println!("pedir a quem morreu: {:?}", enviar(&mut conta));
    println!("sobrou um nome morto: {:?}", port_mod_refs(porta, NOME_MORTO, -1));
}

/// Quem tem a porta de uma tarefa pode mexer nela, mesmo de fora.
fn emprestar_a_tarefa(servico: Porta) {
    let (leitura, escrita) = pipe().unwrap();
    let tarefa = filho_que_manda(
        servico,
        || (task_self(), COPY_SEND),
        |_| {
            close(escrita).unwrap();
            read(leitura, &mut [0]).unwrap();
        },
    );
    println!("não é a nossa: {}", tarefa != task_self());
    println!("a bootstrap do filho: {}", bootstrap::ler_de(tarefa) == Ok(servico));
    println!("pelas chamadas diretas, não: {:?}", port_allocate_em(tarefa, RECEBER));
    close(escrita).unwrap();
    wait4(QUALQUER, 0).unwrap();
    println!("depois do fim: {:?}", bootstrap::ler_de(tarefa));
}

/// Quem envia para uma fila cheia espera haver lugar, ou a porta morrer.
fn fila_cheia(servico: Porta) {
    const MUITAS: u32 = 12;
    let pausa = || {
        let porta = mach_reply_port();
        let (opcoes, mut c) = (opcao::RECEBER | opcao::PRAZO_PARA_RECEBER, Conta::default());
        // SAFETY: o tamanho é o da conta.
        unsafe { mach_msg(&mut c.cabecalho, opcoes, 0, size_of::<Conta>() as u32, porta, 50) };
    };
    let encher = |quantas| {
        if let Lado::Filho = fork().unwrap() {
            let servico = bootstrap::ler().unwrap();
            for i in 0..quantas {
                let mut conta = Conta { numeros: [i, 0], ..Default::default() };
                conta.cabecalho.bits = bits(COPY_SEND, 0);
                conta.cabecalho.remota = servico;
                let codigo = enviar(&mut conta);
                if codigo != OK || i == quantas - 1 {
                    println!("a de número {i}: {codigo:?}");
                }
            }
            sair(0);
        }
        pausa(); // dá tempo de a fila encher
    };

    encher(MUITAS);
    let mut conta = Conta::default();
    let na_ordem = (0..MUITAS).all(|i| receber(servico, &mut conta) == OK && conta.numeros[0] == i);
    wait4(QUALQUER, 0).unwrap();
    println!("todas, na ordem: {na_ordem}");

    encher(6); // a última não cabe
    port_mod_refs(servico, RECEBER, -1);
    wait4(QUALQUER, 0).unwrap();
}
