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
use core::sync::atomic::{AtomicU64, Ordering};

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
    /// Os conjuntos de que faz parte, um bit para cada.
    conjuntos: Bits,
    /// Em um conjunto, recebe-se primeiro de quem tem o menor número aqui.
    vez: u64,
    /// O direito de receber está em uma mensagem na fila desta outra porta.
    indo_para: Option<u8>,
    /// A mensagem em que o direito de receber será devolvido. Já fica pronta
    /// desde o pedido: na hora de usá-la, pode não haver memória.
    ao_morrer: Option<Caixa<Mensagem>>,
}

/// Um bit para cada porta que existe.
type Bits = u128;

impl Porta {
    const VAGA: Self = Self {
        direitos: 0,
        viva: false,
        do_kernel: false,
        avisos: 0,
        quantas: 0,
        primeira: None,
        conjuntos: 0,
        vez: 0,
        indo_para: None,
        ao_morrer: None,
    };

    /// O tamanho do que se receberia agora.
    fn proximo_tamanho(&self) -> Option<u32> {
        if self.avisos > 0 {
            return Some(Mensagem::CABECALHO);
        }
        self.primeira.as_ref().map(|m| m.tamanho)
    }

    /// Vai para o fim da vez, nos conjuntos.
    fn esperar_a_vez(&mut self) {
        static ULTIMA: AtomicU64 = AtomicU64::new(0);
        self.vez = ULTIMA.fetch_add(1, Ordering::Relaxed);
    }

    fn por_aviso(&mut self) {
        if self.proximo_tamanho().is_none() {
            self.esperar_a_vez();
        }
        match self.ultima() {
            Some(ultima) => ultima.avisos_depois += 1,
            None => self.avisos += 1,
        }
    }

    fn ultima(&mut self) -> Option<&mut Caixa<Mensagem>> {
        let mut atual = self.primeira.as_mut()?;
        while atual.proxima.is_some() {
            atual = atual.proxima.as_mut()?;
        }
        Some(atual)
    }

    fn por_mensagem(&mut self, mensagem: Caixa<Mensagem>) {
        if self.proximo_tamanho().is_none() {
            self.esperar_a_vez();
        }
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
    /// Receber de várias portas como se fossem uma.
    Conjunto,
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

/// Acorda quem espera por esta porta, direto ou por um conjunto.
fn anunciar(porta: u8) {
    let conjuntos = usar(porta, |p| p.conjuntos);
    threads::acordar(Evento::Porta(porta));
    for conjunto in em_ordem(conjuntos) {
        threads::acordar(Evento::Porta(conjunto));
    }
}

/// As posições dos bits ligados.
fn em_ordem(bits: Bits) -> impl Iterator<Item = u8> {
    (0..MAXIMO as u8).filter(move |&i| bits & bit(i) != 0)
}

const fn bit(porta: u8) -> Bits {
    1 << porta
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

    /// Cria um conjunto vazio. Ele ocupa o lugar de uma porta, mas não tem fila.
    pub fn criar_conjunto() -> Option<Self> {
        let mut direito = Self::criar(false)?;
        direito.tipo = Tipo::Conjunto;
        Some(direito)
    }

    /// Mais um direito de enviar para a mesma porta.
    pub fn para_enviar(&self, tipo: Tipo) -> Self {
        assert!(matches!(tipo, Tipo::Enviar | Tipo::UmaVez), "só um pode receber");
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
        if self.tipo == Tipo::UmaVez {
            self.tipo = Tipo::Enviar;
        }
    }

    /// Põe a porta em um conjunto. `false`: já estava.
    pub fn entrar(&self, conjunto: &Self) -> bool {
        let novo = bit(conjunto.porta);
        let estava = usar(self.porta, |p| {
            let estava = p.conjuntos & novo != 0;
            p.conjuntos |= novo;
            estava
        });
        !estava
    }

    /// Tira a porta de um conjunto. `false`: não estava.
    pub fn sair(&self, conjunto: &Self) -> bool {
        let velho = bit(conjunto.porta);
        usar(self.porta, |p| {
            let estava = p.conjuntos & velho != 0;
            p.conjuntos &= !velho;
            estava
        })
    }

    /// Este direito de receber vai em uma mensagem para `destino`. Diz se ainda
    /// haverá como alcançá-lo.
    ///
    /// Uma porta na própria fila só poderia ser recebida por quem já a tivesse,
    /// ou seja, por ninguém. O mesmo vale se `a` está na fila de `b`, e `b` na de
    /// `a`. Por isso seguimos o caminho do destino até uma porta parada.
    pub fn viajar(&self, destino: &Self) -> bool {
        PORTAS.usar(|portas| {
            portas[self.porta as usize].conjuntos = 0;
            let mut atual = Some(destino.porta);
            while let Some(porta) = atual {
                if porta == self.porta {
                    return false;
                }
                atual = portas[porta as usize].indo_para;
            }
            portas[self.porta as usize].indo_para = Some(destino.porta);
            true
        })
    }

    /// O direito de receber chegou a uma tarefa.
    pub fn chegar(&self) {
        usar(self.porta, |p| p.indo_para = None);
    }

    /// Quando este direito de receber for descartado, ele irá em `aviso`, em vez
    /// de a porta morrer. Só se pode pedir uma vez; se já foi, devolve o aviso.
    pub fn ao_morrer(&self, aviso: Caixa<Mensagem>) -> Result<(), Caixa<Mensagem>> {
        usar(self.porta, |p| match p.ao_morrer {
            Some(_) => Err(aviso),
            None => {
                p.ao_morrer = Some(aviso);
                Ok(())
            }
        })
    }
}

impl Drop for Direito {
    fn drop(&mut self) {
        match self.tipo {
            Tipo::Enviar => {}
            Tipo::UmaVez => {
                // Ninguém vai responder, e quem espera precisa saber. Um aviso
                // não pode falhar por falta de memória. Por isso só contamos.
                usar(self.porta, |p| {
                    if p.viva {
                        p.por_aviso();
                    }
                });
                anunciar(self.porta);
            }
            Tipo::Conjunto => {
                let este = bit(self.porta);
                PORTAS.usar(|portas| portas.iter_mut().for_each(|p| p.conjuntos &= !este));
            }
            Tipo::Receber => return encerrar(self.porta),
        }
        usar(self.porta, |p| p.direitos -= 1);
    }
}

/// O direito de receber desta porta foi descartado.
///
/// A fila dela pode ter direitos de receber de outras, com outras dentro. Uma
/// função que chamasse a si mesma estouraria a pilha do kernel, e um programa
/// escolheria quando. Por isso anotamos o que falta e fazemos um por vez.
fn encerrar(porta: u8) {
    let mut faltam = bit(porta);
    while let Some(porta) = em_ordem(faltam).next() {
        faltam &= !bit(porta);
        if let Some(aviso) = usar(porta, |p| p.ao_morrer.take())
            && devolver(porta, aviso)
        {
            continue;
        }
        usar(porta, |p| p.viva = false);
        // As mensagens têm direitos, então são descartadas fora de `usar`.
        while let Some(mut mensagem) = usar(porta, Porta::tirar_mensagem) {
            for lugar in &mut mensagem.portas {
                if let Some(direito) = lugar.take_if(|d| d.tipo == Tipo::Receber) {
                    faltam |= bit(direito.porta);
                    core::mem::forget(direito); // agora é esta função que o tem
                }
            }
        }
        anunciar(porta);
        usar(porta, |p| {
            (p.conjuntos, p.indo_para) = (0, None);
            p.direitos -= 1;
        });
    }
}

/// Manda o direito de receber a quem o pediu de volta. `false`: não há mais quem
/// possa recebê-lo, e a porta precisa morrer.
fn devolver(porta: u8, mut aviso: Caixa<Mensagem>) -> bool {
    let direito = Direito { porta, tipo: Tipo::Receber };
    let destino = aviso.destino();
    if !destino.viva() || !direito.viajar(destino) {
        core::mem::forget(direito); // continua com quem chamou
        return false;
    }
    aviso.portas[0] = Some(direito);
    // É para um direito de enviar uma vez, que nunca espera.
    _ = enviar(aviso, Some(0));
    true
}

/// Põe a mensagem na fila do destino dela. Se estiver cheia, espera até
/// `prazo`; se ele passar, devolve a mensagem.
///
/// Uma mensagem para uma porta que morreu some, e isso não é erro. O mesmo vale
/// para a que levaria uma porta para dentro dela mesma.
pub fn enviar(mensagem: Caixa<Mensagem>, prazo: Option<u64>) -> Result<(), Caixa<Mensagem>> {
    if mensagem.circular {
        return Ok(());
    }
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
    anunciar(porta);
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

/// O lado de quem recebe, de uma porta ou de um conjunto. Só vale enquanto a tarefa tiver o direito.
#[derive(Clone, Copy)]
pub struct Recepcao(u8);

impl Direito {
    pub fn recepcao(&self) -> Recepcao {
        assert!(matches!(self.tipo, Tipo::Receber | Tipo::Conjunto));
        Recepcao(self.porta)
    }
}

impl Recepcao {
    /// Espera haver algo. Diz em que porta e o tamanho, sem tirar da fila.
    /// `None`: o prazo passou.
    pub fn esperar(self, prazo: Option<u64>) -> Option<(Recepcao, u32)> {
        let mut achado = None;
        threads::esperar_ate(Evento::Porta(self.0), prazo, || {
            achado = PORTAS.usar(|portas| {
                let esta = |(i, p): &(usize, &Porta)| {
                    *i == self.0 as usize || p.conjuntos & bit(self.0) != 0
                };
                let com_algo = portas.iter().enumerate().filter(esta);
                let com_algo = com_algo.filter_map(|(i, p)| Some((p.vez, i, p.proximo_tamanho()?)));
                com_algo.min().map(|(_, i, tamanho)| (Self(i as u8), tamanho))
            });
            achado.is_some()
        });
        achado
    }

    /// Tira da fila o que `esperar` encontrou, na porta que ele indicou.
    pub fn tirar(self) -> Entrega {
        let entrega = usar(self.0, |p| {
            let entrega = if p.avisos > 0 {
                p.avisos -= 1;
                Entrega::Aviso
            } else {
                Entrega::Mensagem(p.tirar_mensagem().expect("quem chamou esperou"))
            };
            p.esperar_a_vez(); // se sobrou algo, as outras vêm antes
            entrega
        });
        threads::acordar(Evento::Porta(self.0)); // há lugar para mais uma
        entrega
    }

    pub fn e_de(self, direito: &Direito) -> bool {
        direito.porta == self.0
    }
}
