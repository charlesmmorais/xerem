//! Como achar um serviço pelo nome e como ser um.
//!
//! Quem responde é o programa `iniciador`, pela porta de bootstrap. As mensagens
//! são nossas. O `launchd` da Apple faz o mesmo papel, mas fala outro protocolo.

use crate::mach::{direito::*, modo::*, *};

/// O tamanho do maior nome de serviço.
pub const NOME: usize = 24;

pub const PROCURAR: u32 = 1000;
pub const ASSUMIR: u32 = 1001;
pub const TERMINOU: u32 = 1002;

/// Um pedido ao iniciador.
#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Pedido {
    pub cabecalho: Cabecalho,
    pub nome: [u8; NOME],
    /// Só em `TERMINOU`: qual partida, e o status dela.
    pub numeros: [u32; 2],
    pub rabicho: [u32; 2],
}

/// A resposta: uma porta, ou nenhuma se não há um serviço assim.
#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Resposta {
    pub cabecalho: Cabecalho,
    pub quantas: u32,
    pub porta: PortaNoCorpo,
    pub rabicho: [u32; 2],
}

// SAFETY: as duas só têm números.
unsafe impl Mensagem for Pedido {}
// SAFETY: a mesma coisa.
unsafe impl Mensagem for Resposta {}

/// O direito de enviar pedidos a um serviço. Ele pode nem estar rodando: o
/// primeiro pedido o faz começar.
pub fn procurar(nome: &str) -> Option<Porta> {
    perguntar(PROCURAR, nome)
}

/// O direito de receber os pedidos de um serviço. É o que ele faz ao começar.
/// `None` se outro já está atendendo.
pub fn assumir(nome: &str) -> Option<Porta> {
    perguntar(ASSUMIR, nome)
}

fn perguntar(id: u32, nome: &str) -> Option<Porta> {
    let iniciador = bootstrap::ler().ok().filter(|&porta| porta != 0)?;
    let mut pedido = Pedido::default();
    pedido.nome.get_mut(..nome.len())?.copy_from_slice(nome.as_bytes());
    pedido.cabecalho.id = id;
    let mut resposta = Resposta::default();
    let codigo = pedir(iniciador, &mut pedido, &mut resposta);
    port_deallocate(iniciador);
    let porta = resposta.porta.nome;
    (codigo == OK && resposta.cabecalho.id == id + 100 && porta != 0).then_some(porta)
}

/// Manda um pedido e espera a resposta. Se quem atendia morrer antes, o que
/// chega é o aviso do kernel, de número 71: confira o `id`.
pub fn pedir<P: Mensagem, R: Mensagem>(para: Porta, pedido: &mut P, resposta: &mut R) -> Codigo {
    let porta = mach_reply_port();
    // SAFETY: toda mensagem começa com um cabeçalho.
    let cabecalho = unsafe { &mut *(&raw mut *pedido).cast::<Cabecalho>() };
    cabecalho.bits = bits(COPY_SEND, MAKE_SEND_ONCE);
    cabecalho.remota = para;
    cabecalho.local = porta;
    let codigo = match enviar(pedido) {
        OK => receber(porta, resposta),
        erro => erro,
    };
    port_mod_refs(porta, RECEBER, -1);
    codigo
}
