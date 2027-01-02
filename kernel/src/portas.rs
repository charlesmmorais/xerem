//! Portas: por onde as tarefas conversam.
//!
//! Uma porta é uma fila de mensagens guardada no kernel. Ninguém a alcança sem
//! ter um *direito* sobre ela: só um pode receber, e muitos podem enviar. Quem
//! tem um direito pode mandá-lo a outro dentro de uma mensagem, e só assim ele
//! se espalha. Não há como adivinhar uma porta.

use crate::memoria::caixa::Caixa;
use crate::mensagens::Mensagem;
use crate::threads::{self, Evento};
use crate::unico::Unico;

/// Quantas mensagens esperam em uma porta antes de quem envia ter que esperar.
const LIMITE_DA_FILA: u32 = 5;

struct Porta {
    /// Quantos direitos existem sobre ela, de qualquer tipo, onde quer que
    /// estejam. Zero: o lugar está vago.
    direitos: u32,
    /// Ainda há quem receba. Depois que morre, não volta a viver.
    viva: bool,
    /// Quem atende é o kernel, não um programa.
    do_kernel: bool,
    /// Avisos que vêm antes da primeira mensagem; ver `Mensagem::avisos_depois`.
    avisos: u32,
    quantas: u32,
    primeira: Option<Caixa<Mensagem>>,
}

impl Porta {
    const VAGA: Self =
        Self { direitos: 0, viva: false, do_kernel: false, avisos: 0, quantas: 0, primeira: None };

    fn ultima(&mut self) -> Option<&mut Caixa<Mensagem>> {
        let mut atual = self.primeira.as_mut()?;
        while atual.proxima.is_some() {
            atual = atual.proxima.as_mut()?;
        }
        Some(atual)
    }

    fn por_mensagem(&mut self, mensagem: Caixa<Mensagem>) {
        match self.ultima() {
            Some(ultima) => ultima.proxima = Some(mensagem),
            None => self.primeira = Some(mensagem),
        }
        self.quantas += 1;
    }

    fn tirar_mensagem(&mut self) -> Option<Caixa<Mensagem>> {
        let mut mensagem = self.primeira.take()?;
        self.primeira = mensagem.proxima.take();
        self.avisos = mensagem.avisos_depois;
        self.quantas -= 1;
        Some(mensagem)
    }
}

const MAXIMO: usize = 128;
static PORTAS: Unico<[Porta; MAXIMO]> = Unico::novo([Porta::VAGA; MAXIMO]);

pub fn quantas_existem() -> usize {
    PORTAS.usar(|portas| portas.iter().filter(|p| p.direitos > 0).count())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tipo {
    Receber,
    Enviar,
    /// Enviar uma única vez. É como se pede resposta: quem o recebe ou responde
    /// ou o perde, e nesse caso a porta fica sabendo.
    UmaVez,
}

/// Um direito sobre uma porta. Enquanto houver algum, a porta existe; o de
/// receber, que é único, a mantém viva.
///
/// Descartar um direito mexe em `PORTAS`. Por isso nenhum pode ser descartado
/// por quem já a está usando.
pub struct Direito {
    porta: u8,
    tipo: Tipo,
}

fn usar<R>(porta: u8, acao: impl FnOnce(&mut Porta) -> R) -> R {
    PORTAS.usar(|portas| acao(&mut portas[porta as usize]))
}

impl Direito {
    /// Cria uma porta e devolve o direito de receber dela. `None`: não há vaga.
    pub fn criar(do_kernel: bool) -> Option<Self> {
        PORTAS.usar(|portas| {
            let vaga = portas.iter().position(|p| p.direitos == 0)?;
            portas[vaga] = Porta { direitos: 1, viva: true, do_kernel, ..Porta::VAGA };
            Some(Self { porta: vaga as u8, tipo: Tipo::Receber })
        })
    }

    /// Mais um direito de enviar para a mesma porta.
    pub fn para_enviar(&self, tipo: Tipo) -> Self {
        assert!(tipo != Tipo::Receber, "só um pode receber");
        usar(self.porta, |p| p.direitos += 1);
        Self { porta: self.porta, tipo }
    }

    pub fn tipo(&self) -> Tipo {
        self.tipo
    }

    pub fn mesma_porta(&self, outro: &Self) -> bool {
        self.porta == outro.porta
    }

    pub fn viva(&self) -> bool {
        usar(self.porta, |p| p.viva)
    }

    pub fn do_kernel(&self) -> bool {
        usar(self.porta, |p| p.do_kernel)
    }

    /// Descarta o direito de enviar uma vez, porque a vez já foi usada.
    pub fn usado(mut self) {
        self.tipo = Tipo::Enviar;
    }
}

impl Drop for Direito {
    fn drop(&mut self) {
        match self.tipo {
            Tipo::Enviar => {}
            Tipo::UmaVez => usar(self.porta, |p| {
                // Ninguém vai responder, e quem espera precisa saber. Um aviso
                // não pode falhar por falta de memória. Por isso só contamos.
                if p.viva {
                    match p.ultima() {
                        Some(ultima) => ultima.avisos_depois += 1,
                        None => p.avisos += 1,
                    }
                }
            }),
            Tipo::Receber => {
                usar(self.porta, |p| p.viva = false);
                // As mensagens têm direitos, então são descartadas fora de `usar`.
                while let Some(mensagem) = usar(self.porta, Porta::tirar_mensagem) {
                    drop(mensagem);
                }
            }
        }
        if self.tipo != Tipo::Enviar {
            threads::acordar(Evento::Porta(self.porta));
        }
        usar(self.porta, |p| p.direitos -= 1);
    }
}

/// Põe a mensagem na fila do destino dela. Se estiver cheia, espera até
/// `prazo`; se ele passar, devolve a mensagem.
///
/// Uma mensagem para uma porta que morreu some, e isso não é erro.
pub fn enviar(mensagem: Caixa<Mensagem>, prazo: Option<u64>) -> Result<(), Caixa<Mensagem>> {
    let Direito { porta, tipo } = *mensagem.destino();
    let mut mensagem = Some(mensagem);
    threads::esperar_ate(Evento::Porta(porta), prazo, || {
        usar(porta, |p| {
            if p.viva && (p.quantas < LIMITE_DA_FILA || tipo == Tipo::UmaVez) {
                p.por_mensagem(mensagem.take().expect("só entra na fila uma vez"));
            }
            mensagem.is_none() || !p.viva
        })
    });
    threads::acordar(Evento::Porta(porta));
    match mensagem {
        Some(mensagem) if mensagem.destino().viva() => Err(mensagem),
        _ => Ok(()),
    }
}

/// O que se recebe de uma porta.
pub enum Entrega {
    Mensagem(Caixa<Mensagem>),
    /// Um direito de enviar uma vez foi descartado sem ser usado.
    Aviso,
}

/// O lado de quem recebe. Só vale enquanto a tarefa tiver o direito.
#[derive(Clone, Copy)]
pub struct Recepcao(u8);

impl Direito {
    pub fn recepcao(&self) -> Recepcao {
        assert!(self.tipo == Tipo::Receber);
        Recepcao(self.porta)
    }
}

impl Recepcao {
    /// Espera haver algo e diz o tamanho, sem tirar da fila. `None`: o prazo
    /// passou.
    pub fn esperar(self, prazo: Option<u64>) -> Option<u32> {
        let mut tamanho = None;
        threads::esperar_ate(Evento::Porta(self.0), prazo, || {
            tamanho = usar(self.0, |p| match &p.primeira {
                _ if p.avisos > 0 => Some(Mensagem::CABECALHO),
                Some(mensagem) => Some(mensagem.tamanho),
                None => None,
            });
            tamanho.is_some()
        });
        tamanho
    }

    /// Tira da fila o que `esperar` encontrou.
    pub fn tirar(self) -> Entrega {
        let entrega = usar(self.0, |p| {
            if p.avisos > 0 {
                p.avisos -= 1;
                return Entrega::Aviso;
            }
            Entrega::Mensagem(p.tirar_mensagem().expect("quem chamou esperou"))
        });
        threads::acordar(Evento::Porta(self.0)); // há lugar para mais uma
        entrega
    }
}
