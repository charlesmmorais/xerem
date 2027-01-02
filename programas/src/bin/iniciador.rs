//! O primeiro programa: cuida dos serviços, no papel do `launchd`.
//!
//! Guarda a porta de cada serviço desde o começo, com ele rodando ou não. Quem
//! procura recebe o direito de enviar na hora. Quando chega o primeiro pedido,
//! o serviço é iniciado, assume a porta e encontra o pedido na fila.
//!
//! Uso: `iniciador programa argumentos...`. Sem nada, roda o shell. Termina junto
//! com ele, e com o mesmo código.
#![no_std]
#![no_main]

use core::ffi::{CStr, c_char};
use core::ptr::null;
use programas::mach::{direito::*, modo::*, opcao, *};
use programas::servicos::{ASSUMIR, PROCURAR, Pedido, Resposta, TERMINOU};
use programas::{Argumentos, Lado, QUALQUER, SEM_ESPERAR, Status, execve, fork, sair, wait4};

programas::principal!(principal);

/// Os serviços que existem. No macOS, cada um é um arquivo em `LaunchDaemons`.
const SERVICOS: [(&str, &CStr); 2] = [("soma", c"/xerem/soma"), ("quebrado", c"/xerem/nao-existe")];

#[derive(Clone, Copy, PartialEq)]
enum Estado {
    /// A porta está conosco, no conjunto, à espera de um pedido.
    Parado,
    /// Iniciado nesta partida, ainda não veio buscar a porta.
    Comecando(u32),
    /// O programa tem a porta.
    Atendendo,
    /// Não começou, e desistimos dele.
    Quebrado,
}

#[derive(Clone, Copy)]
struct Servico {
    estado: Estado,
    porta: Porta,
}

struct Iniciador {
    /// Por onde chegam os pedidos a nós e os avisos do kernel.
    central: Porta,
    /// A central e as portas dos serviços parados.
    conjunto: Porta,
    servicos: [Servico; SERVICOS.len()],
    partidas: u32,
}

fn principal(argumentos: Argumentos) -> u8 {
    let central = port_allocate(RECEBER).unwrap();
    let conjunto = port_allocate(CONJUNTO).unwrap();
    assert_eq!(port_insert_member(central, conjunto), OK);
    assert_eq!(bootstrap::trocar(central, MAKE_SEND), OK);

    let servicos = SERVICOS.map(|_| {
        let porta = port_allocate(RECEBER).unwrap();
        // Este direito de enviar fica sempre aqui. É dele que saem os outros, e
        // é ele que mantém o nome enquanto o de receber está com o serviço.
        assert_eq!(port_insert_right(porta, porta, MAKE_SEND), OK);
        Servico { estado: Estado::Parado, porta }
    });
    let mut eu = Iniciador { central, conjunto, servicos, partidas: 0 };
    (0..SERVICOS.len()).for_each(|i| eu.guardar(i));

    // O shell, ou o programa que nos pediram.
    let mut lista = [null(); 16];
    lista[0] = c"/xerem/sh".as_ptr();
    for (lugar, argumento) in lista[..15].iter_mut().zip(argumentos.iter().skip(1)) {
        *lugar = argumento.as_ptr();
    }
    let principal = eu.iniciar(&lista).expect("sem recursos para o primeiro programa");

    let status = eu.atender(principal);
    // Sem nós, ninguém mais chega aos serviços. Eles terminam quando se cansam de
    // esperar, e então não sobra nenhum filho.
    port_mod_refs(conjunto, CONJUNTO, -1);
    port_mod_refs(central, RECEBER, -1);
    while wait4(QUALQUER, 0).is_ok() {}
    match (status.codigo(), status.sinal()) {
        (Some(codigo), _) => codigo as u8,
        (_, sinal) => 128 + sinal.unwrap_or(0) as u8,
    }
}

impl Iniciador {
    /// Atende até o programa daquela partida terminar.
    fn atender(&mut self, principal: u32) -> Status {
        loop {
            let de = self.quem_chama();
            if de != self.central {
                // Um pedido para um serviço parado. Não mexemos nele.
                let qual = self.servicos.iter().position(|s| s.porta == de).unwrap();
                self.acordar(qual);
                continue;
            }
            let mut pedido = Pedido::default();
            assert_eq!(receber(self.central, &mut pedido), OK);
            match pedido.cabecalho.id {
                PROCURAR | ASSUMIR => self.responder(&pedido),
                PORTA_DEVOLVIDA => self.voltou(&pedido),
                TERMINOU => {
                    let [partida, status] = pedido.numeros;
                    if partida == principal {
                        return Status(status);
                    }
                    self.terminou(partida);
                    while matches!(wait4(QUALQUER, SEM_ESPERAR), Ok((1.., _))) {}
                }
                _ => _ = port_deallocate(pedido.cabecalho.remota), // não entendemos
            }
        }
    }

    /// Espera haver uma mensagem em alguma porta e diz em qual, sem tirá-la.
    fn quem_chama(&self) -> Porta {
        let mut espiada = Cabecalho::default();
        let opcoes = opcao::RECEBER | opcao::SE_NAO_COUBER_DEIXAR | opcao::E_DIZER_DE_QUEM;
        // Nenhuma mensagem cabe em 16 bytes, e a resposta é sempre "não coube".
        // SAFETY: o cabeçalho tem mais do que isso.
        unsafe { mach_msg(&mut espiada, opcoes, 0, 16, self.conjunto, 0) };
        espiada.local
    }

    /// Passa a vigiar a porta de um serviço que não está rodando.
    fn guardar(&mut self, qual: usize) {
        let Servico { porta, .. } = self.servicos[qual];
        assert_eq!(port_insert_member(porta, self.conjunto), OK);
        self.servicos[qual].estado = Estado::Parado;
    }

    fn acordar(&mut self, qual: usize) {
        // Fora do conjunto, o mesmo pedido não nos chama outra vez.
        port_extract_member(self.servicos[qual].porta, self.conjunto);
        let lista = [SERVICOS[qual].1.as_ptr(), c"servico".as_ptr(), null()];
        match self.iniciar(&lista) {
            Some(partida) => self.servicos[qual].estado = Estado::Comecando(partida),
            None => self.desistir(qual),
        }
    }

    fn responder(&mut self, pedido: &Pedido) {
        let fim = pedido.nome.iter().position(|&b| b == 0).unwrap_or(pedido.nome.len());
        let qual = SERVICOS.iter().position(|(nome, _)| nome.as_bytes() == &pedido.nome[..fim]);
        let id = pedido.cabecalho.id;
        let nenhuma = (0, COPY_SEND);
        let (porta, modo) = match qual.map(|i| &mut self.servicos[i]) {
            None | Some(Servico { estado: Estado::Quebrado, .. }) => nenhuma,
            Some(servico) if id == PROCURAR => (servico.porta, COPY_SEND),
            Some(Servico { estado: Estado::Atendendo, .. }) => nenhuma,
            Some(servico) => {
                servico.estado = Estado::Atendendo;
                // Quando o serviço terminar, queremos a porta de volta.
                pedir_de_volta(servico.porta, self.central);
                (servico.porta, MOVE_RECEIVE)
            }
        };
        let mut resposta = Resposta {
            cabecalho: Cabecalho {
                bits: COMPLEXA | bits(MOVE_SEND_ONCE, 0),
                remota: pedido.cabecalho.remota,
                id: id + 100,
                ..Default::default()
            },
            quantas: 1,
            porta: PortaNoCorpo::nova(porta, modo),
            ..Default::default()
        };
        // Se quem pediu já morreu, a porta que íamos entregar volta sozinha.
        enviar(&mut resposta);
    }

    /// O serviço terminou, por bem ou por mal, e o kernel nos devolveu a porta.
    /// Os pedidos que ele não leu continuam nela.
    fn voltou(&mut self, aviso: &Pedido) {
        // O aviso tem a forma de uma `Resposta`: a quantidade e depois a porta.
        let porta = u32::from_le_bytes(aviso.nome[4..8].try_into().unwrap());
        if let Some(qual) = self.servicos.iter().position(|s| s.porta == porta) {
            self.guardar(qual);
        }
    }

    /// Uma partida acabou. Só importa se o serviço nem chegou a assumir a porta.
    fn terminou(&mut self, partida: u32) {
        let qual = self.servicos.iter().position(|s| s.estado == Estado::Comecando(partida));
        if let Some(qual) = qual {
            self.desistir(qual);
        }
    }

    /// Descarta a porta, e com ela os pedidos. Quem espera resposta é avisado.
    fn desistir(&mut self, qual: usize) {
        self.servicos[qual].estado = Estado::Quebrado;
        port_mod_refs(self.servicos[qual].porta, RECEBER, -1);
    }

    /// Roda um programa e devolve o número da partida. Quando ele terminar, chega
    /// uma mensagem `TERMINOU` com esse número.
    ///
    /// `wait4` e `mach_msg` esperam coisas diferentes, e nós só podemos parar em
    /// uma. Por isso cada programa tem um vigia: outro processo, que espera pelo
    /// programa e nos conta por mensagem.
    fn iniciar(&mut self, lista: &[*const c_char]) -> Option<u32> {
        self.partidas += 1;
        if let Lado::Pai(_) = fork().ok()? {
            return Some(self.partidas);
        }
        let status = match fork() {
            Ok(Lado::Filho) => {
                // SAFETY: a lista termina em nulo, e os textos, em zero.
                unsafe { execve(lista[0], lista.as_ptr()) };
                sair(127);
            }
            Ok(Lado::Pai(_)) => wait4(QUALQUER, 0).unwrap().1,
            Err(_) => Status(126 << 8),
        };
        let mut recado = Pedido { numeros: [self.partidas, status.0], ..Default::default() };
        recado.cabecalho = Cabecalho {
            bits: bits(COPY_SEND, 0),
            remota: bootstrap::ler().unwrap(),
            id: TERMINOU,
            ..Default::default()
        };
        enviar(&mut recado); // se o iniciador já terminou, ninguém quer saber
        sair(0)
    }
}
