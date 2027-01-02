//! As chamadas da classe Mach e os pedidos que chegam por mensagem ao kernel.
//!
//! No Mach quase nada é chamada direta. Pede-se algo a uma tarefa mandando uma
//! mensagem para a porta dela, e quem recebe é o kernel. As chamadas daqui são
//! a exceção: mandar e receber mensagens, e atalhos para o que é mais comum.

use crate::excecoes::{Quadro, Recusa, copiar_do_usuario, copiar_para_o_usuario};
use crate::memoria::caixa::Caixa;
use crate::memoria::{Virtual, tabelas};
use crate::mensagens::{Mensagem, mach_msg, numero};
use crate::nomes::{self, MORTA, Modo, NENHUMA};
use crate::portas::{Direito, Tipo};
use crate::processos::{self, com_portas, com_tarefa};
use crate::tarefas;

const OK: u32 = 0;
const ENDERECO_INVALIDO: u32 = 1;
const SEM_ESPACO: u32 = 3;
const ARGUMENTO_INVALIDO: u32 = 4;
const JA_PEDIDO: u32 = 5;
const FALTA_DE_RECURSOS: u32 = 6;
/// O programa deu um endereço que não dá para ler ou escrever.
const MEMORIA_INACESSIVEL: u32 = 10;

/// Os atalhos só valem para a própria tarefa. Para outra, só por mensagem.
const NAO_E_A_PROPRIA: u32 = 0x1000_0003;

/// O que a chamada responde em rax, ou `None` se ela não existe.
pub fn atender(chamada: u64, quadro: &Quadro) -> Option<u32> {
    let (a, b, c, d) = (quadro.rdi, quadro.rsi, quadro.rdx, quadro.r10);
    let propria = || com_portas(|p| p.e_a_propria(a as u32));
    let resposta = match chamada {
        10 | 12 | 16 | 18 | 19 | 21..=23 | 77 if !propria() => NAO_E_A_PROPRIA,
        10 => vm_allocate(Virtual(b), c, d as u32),
        12 => vm_deallocate(b, c),
        16 => port_allocate(b as u32, Virtual(c)),
        18 => resultado(com_portas(|p| p.nomes.largar(b as u32))),
        19 => resultado(com_portas(|p| p.nomes.somar(b as u32, c as u32, d as i32))),
        21 => resultado(port_insert_right(b as u32, c as u32, d as u32)),
        22 => resultado(com_portas(|p| p.nomes.entrar(b as u32, c as u32))),
        23 => resultado(com_portas(|p| p.nomes.sair(b as u32, c as u32))),
        26 => com_portas(|p| p.criar()).unwrap_or(NENHUMA),
        28 => com_portas(|p| p.propria()).unwrap_or(NENHUMA),
        31 => {
            let (receber_de, prazo) = (quadro.r8 as u32, quadro.r9 as u32);
            match mach_msg(Virtual(a), b as u32, c as u32, d as u32, receber_de, prazo) {
                Ok(()) => OK,
                Err(erro) => erro as u32,
            }
        }
        77 => {
            let (avisar, modo) = (quadro.r8 as u32, quadro.r9 as u32);
            pedir_aviso(b as u32, c as u32, d as u32, avisar, modo, quadro.setimo_argumento())
        }
        _ => return None,
    };
    Some(resposta)
}

fn resultado(resultado: Result<(), nomes::Erro>) -> u32 {
    resultado.map_or_else(|erro| erro as u32, |()| OK)
}

fn port_allocate(direito: u32, nome: Virtual) -> u32 {
    const RECEBER: u32 = 1;
    const CONJUNTO: u32 = 3;
    let criar = match direito {
        RECEBER => || Direito::criar(false),
        CONJUNTO => Direito::criar_conjunto,
        _ => return nomes::Erro::ValorInvalido as u32,
    };
    let criada = criar().and_then(|d| com_portas(|p| p.nomes.guardar(d)).ok());
    let Some(criada) = criada else { return FALTA_DE_RECURSOS };
    if copiar_para_o_usuario(&criada.to_le_bytes(), nome).is_err() {
        // O programa nunca vai saber que nome a porta tem.
        _ = com_portas(|p| p.nomes.somar(criada, direito, -1));
        return MEMORIA_INACESSIVEL;
    }
    OK
}

fn port_insert_right(nome: u32, de: u32, modo: u32) -> Result<(), nomes::Erro> {
    let modo = Modo::do_numero(modo).ok_or(nomes::Erro::DireitoInvalido)?;
    com_portas(|p| p.nomes.inserir(nome, de, modo))
}

/// `mach_port_request_notification`. Dos avisos que existem, só fazemos um: o que
/// devolve uma porta quando quem a atendia termina.
fn pedir_aviso(
    nome: u32,
    qual: u32,
    contagem: u32,
    avisar: u32,
    modo: u32,
    lugar_do_anterior: Result<u64, Recusa>,
) -> u32 {
    const PORTA_DEVOLVIDA: u32 = 69; // MACH_NOTIFY_PORT_DESTROYED
    let Some(modo) = Modo::do_numero(modo).filter(|m| m.resultado() == Tipo::UmaVez) else {
        return NAO_E_A_PROPRIA; // o XNU usa o mesmo número aqui
    };
    let avisar = match com_portas(|p| p.nomes.retirar(avisar, modo)) {
        Ok(Some(direito)) => direito,
        Ok(None) => return nomes::Erro::PortaMorta as u32,
        Err(erro) => return erro as u32,
    };
    // Daqui em diante, desistir descarta `avisar`, e quem receberia fica sabendo.
    if nome == NENHUMA || nome == MORTA {
        return ARGUMENTO_INVALIDO;
    }
    if qual != PORTA_DEVOLVIDA || contagem != 0 {
        return nomes::Erro::ValorInvalido as u32;
    }
    let Some(aviso) = Mensagem::de_devolucao(avisar) else { return FALTA_DE_RECURSOS };
    match com_portas(|p| p.nomes.com_quem_recebe(nome, |d| d.ao_morrer(aviso))) {
        Ok(Ok(())) => {}
        Ok(Err(_)) => return JA_PEDIDO,
        Err(erro) => return erro as u32,
    }
    // Aqui iria o pedido anterior, que nunca há.
    let escrito = lugar_do_anterior
        .and_then(|lugar| copiar_para_o_usuario(&NENHUMA.to_le_bytes(), Virtual(lugar)));
    if escrito.is_ok() { OK } else { MEMORIA_INACESSIVEL }
}

fn vm_allocate(lugar: Virtual, tamanho: u64, opcoes: u32) -> u32 {
    const EM_QUALQUER_LUGAR: u32 = 1;
    let mut bytes = [0; 8];
    if copiar_do_usuario(lugar, &mut bytes).is_err() {
        return MEMORIA_INACESSIVEL;
    }
    if opcoes & !EM_QUALQUER_LUGAR != 0 {
        return ARGUMENTO_INVALIDO;
    }
    let pedido = (opcoes & EM_QUALQUER_LUGAR == 0).then(|| u64::from_le_bytes(bytes));
    let endereco = match com_tarefa(|t| t.pedir_memoria(pedido, tamanho)) {
        Ok(endereco) => endereco,
        Err(tarefas::Erro::Endereco) => return ENDERECO_INVALIDO,
        Err(tarefas::Erro::Tamanho) => return ARGUMENTO_INVALIDO,
        Err(tarefas::Erro::Memoria(tabelas::Erro::JaMapeado)) => return SEM_ESPACO,
        Err(tarefas::Erro::Memoria(tabelas::Erro::SemMemoria)) => return SEM_ESPACO,
    };
    match copiar_para_o_usuario(&endereco.to_le_bytes(), lugar) {
        Ok(()) => OK,
        Err(_) => MEMORIA_INACESSIVEL,
    }
}

fn vm_deallocate(endereco: u64, tamanho: u64) -> u32 {
    match com_tarefa(|t| t.devolver_memoria(endereco, tamanho)) {
        Ok(()) => OK,
        Err(_) => ARGUMENTO_INVALIDO,
    }
}

/// Atende uma mensagem para a porta de uma tarefa, e responde na hora.
///
/// Os números e a ordem dos campos vêm do MIG, a ferramenta com que a Apple
/// gera estas mensagens. Uma resposta tem sempre o `id` do pedido mais 100.
pub fn atender_mensagem(mut pedido: Caixa<Mensagem>) {
    const LER_PORTA: u32 = 3409; // task_get_special_port
    const TROCAR_PORTA: u32 = 3410; // task_set_special_port
    const DIREITO_ERRADO: u32 = -300i32 as u32;
    const ID_DESCONHECIDO: u32 = -303i32 as u32;
    const PEDIDO_MAL_FORMADO: u32 = -304i32 as u32;
    /// A única porta especial que existe aqui.
    const BOOTSTRAP: u32 = 4;
    /// Diz que os números estão escritos do jeito do x86.
    const FORMATO: [u8; 8] = [0, 0, 0, 0, 1, 0, 0, 0];

    let tamanho = pedido.corpo().len();
    let tarefa = pedido.destino().para_enviar(Tipo::Enviar);
    let id = pedido.id;
    let codigo = match (id, tamanho) {
        // Formato e qual porta.
        (LER_PORTA, 12) if numero(pedido.corpo(), 8) == BOOTSTRAP => {
            let porta = processos::com_portas_de(&tarefa, |p| {
                p.bootstrap.as_ref().map(|d| d.para_enviar(Tipo::Enviar))
            });
            // Uma porta, e o descritor dela com o nome por preencher.
            let mut corpo = [0; 16];
            corpo[0] = 1;
            corpo[14] = Modo::MoverEnviar as u8;
            return pedido.responder(id + 100, &corpo, Some(porta.flatten()));
        }
        // Quantidade, descritor, formato e qual porta.
        (TROCAR_PORTA, 28) => match pedido.porta_unica() {
            Some(Some(nova)) if nova.tipo() != Tipo::Enviar => DIREITO_ERRADO,
            Some(nova) if numero(pedido.corpo(), 24) == BOOTSTRAP => {
                let velha = processos::com_portas_de(&tarefa, |p| {
                    core::mem::replace(&mut p.bootstrap, nova)
                });
                drop(velha);
                OK
            }
            Some(_) => ARGUMENTO_INVALIDO,
            None => PEDIDO_MAL_FORMADO,
        },
        (LER_PORTA, 12) => ARGUMENTO_INVALIDO,
        (LER_PORTA | TROCAR_PORTA, _) => PEDIDO_MAL_FORMADO,
        _ => ID_DESCONHECIDO,
    };
    let mut corpo = [0; 12];
    corpo[..8].copy_from_slice(&FORMATO);
    corpo[8..].copy_from_slice(&codigo.to_le_bytes());
    pedido.responder(id.wrapping_add(100), &corpo, None);
}

/// As portas de uma tarefa.
pub struct Portas {
    pub nomes: nomes::Nomes,
    /// A porta que todo filho herda, e por onde encontra as outras.
    pub bootstrap: Option<Direito>,
    /// A que representa a tarefa. Quem recebe por ela é o kernel. Só é criada
    /// quando a tarefa pergunta por ela.
    propria: Option<Direito>,
}

impl Portas {
    /// `None` se a memória acabou.
    pub fn novas() -> Option<Self> {
        Some(Self { nomes: nomes::Nomes::novos()?, bootstrap: None, propria: None })
    }

    /// O que passa de um processo para o filho, ou de um programa para o que
    /// toma o lugar dele. As outras portas, não: nenhum dos dois as espera.
    pub fn herdar(&mut self, de: &Self) {
        self.bootstrap = de.bootstrap.as_ref().map(|d| d.para_enviar(Tipo::Enviar));
    }

    fn criar(&mut self) -> Option<u32> {
        self.nomes.guardar(Direito::criar(false)?).ok()
    }

    /// O nome da porta que representa a própria tarefa.
    fn propria(&mut self) -> Option<u32> {
        if self.propria.is_none() {
            self.propria = Some(Direito::criar(true)?);
        }
        let direito = self.propria.as_ref()?.para_enviar(Tipo::Enviar);
        self.nomes.guardar(direito).ok()
    }

    fn e_a_propria(&mut self, nome: u32) -> bool {
        self.propria.as_ref().is_some_and(|d| self.nomes.corresponde(nome, d))
    }

    pub fn representadas_por(&self, direito: &Direito) -> bool {
        self.propria.as_ref().is_some_and(|d| d.mesma_porta(direito))
    }
}
