//! Os nomes das portas: como cada tarefa se refere às que conhece.
//!
//! Um nome é um número que só vale dentro da tarefa, como um descritor de
//! arquivo. O mesmo 0x203 em duas tarefas são duas portas sem relação.

use crate::memoria::caixa::Caixa;
use crate::portas::{Direito, Recepcao, Tipo};

/// Os códigos que as chamadas sobre nomes devolvem.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum Erro {
    SemEspaco = 3,
    JaNoConjunto = 11,
    ForaDoConjunto = 12,
    JaExiste = 13,
    NomeInvalido = 15,
    DireitoInvalido = 17,
    ValorInvalido = 18,
    PortaMorta = 20,
    JaTemNome = 21,
}

pub const NENHUMA: u32 = 0;
/// O que se recebe no lugar de um direito sobre uma porta que já morreu.
pub const MORTA: u32 = !0;

/// Como um direito passa de uma tarefa para outra.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum Modo {
    MoverReceber = 16,
    MoverEnviar = 17,
    MoverUmaVez = 18,
    Copiar = 19,
    Criar = 20,
    CriarUmaVez = 21,
}

impl Modo {
    pub fn do_numero(numero: u32) -> Option<Self> {
        use Modo::*;
        [MoverReceber, MoverEnviar, MoverUmaVez, Copiar, Criar, CriarUmaVez]
            .into_iter()
            .find(|&modo| modo as u32 == numero)
    }

    /// O tipo de direito que chega ao outro lado.
    pub fn resultado(self) -> Tipo {
        match self {
            Self::MoverReceber => Tipo::Receber,
            Self::MoverEnviar | Self::Copiar | Self::Criar => Tipo::Enviar,
            Self::MoverUmaVez | Self::CriarUmaVez => Tipo::UmaVez,
        }
    }
}

/// O que uma tarefa pode fazer com a porta que tem este nome.
struct Nome {
    /// O direito de receber, ou um conjunto.
    recebe: Option<Direito>,
    /// Um direito de enviar, seja quantas vezes for.
    envia: Option<Direito>,
    /// Quantos direitos de enviar a tarefa tem. São todos iguais, então
    /// guardamos um e contamos.
    vezes: u16,
}

impl Nome {
    fn e_de(&self, direito: &Direito) -> bool {
        let de_uma_vez = self.envia.as_ref().is_some_and(|d| d.tipo() == Tipo::UmaVez);
        !de_uma_vez && self.recebe.iter().chain(&self.envia).any(|d| d.mesma_porta(direito))
    }

    /// Quem recebia desistiu, e o direito de enviar já não serve para nada.
    fn morto(&self) -> bool {
        self.envia.as_ref().is_some_and(|d| !d.viva())
    }

    fn tem(&self, tipo: Tipo) -> bool {
        match tipo {
            Tipo::Receber | Tipo::Conjunto => {
                self.recebe.as_ref().is_some_and(|d| d.tipo() == tipo)
            }
            _ => self.envia.as_ref().is_some_and(|d| d.tipo() == tipo && d.viva()),
        }
    }

    /// Muda quantos direitos de enviar (ou nomes mortos) há.
    fn somar(&mut self, diferenca: i32) -> Result<(), Erro> {
        let soma = self.vezes as i64 + diferenca as i64;
        self.vezes = u16::try_from(soma).map_err(|_| Erro::ValorInvalido)?;
        if self.vezes == 0 {
            self.envia = None;
        }
        Ok(())
    }
}

/// Um lugar na tabela. A geração muda a cada uso. Assim, quem guarda um nome
/// antigo não acerta por engano a porta que veio depois.
struct Vaga {
    geracao: u8,
    nome: Option<Nome>,
}

const MAXIMO: usize = 256;

pub struct Nomes(Caixa<[Vaga; MAXIMO]>);

/// Separa um nome em posição e geração. Como no XNU, a geração fica no byte
/// baixo, que nunca é zero.
fn separar(nome: u32) -> (usize, u8) {
    ((nome >> 8) as usize, nome as u8)
}

impl Nomes {
    pub fn novos() -> Option<Self> {
        Caixa::nova([const { Vaga { geracao: 3, nome: None } }; MAXIMO]).map(Self)
    }

    fn achar(&mut self, nome: u32) -> Result<&mut Nome, Erro> {
        let (posicao, geracao) = separar(nome);
        let vaga = self.0.get_mut(posicao).filter(|v| v.geracao == geracao);
        vaga.and_then(|v| v.nome.as_mut()).ok_or(Erro::NomeInvalido)
    }

    /// Esquece o nome, se ele já não dá direito a nada.
    fn arrumar(&mut self, nome: u32) {
        let vaga = &mut self.0[separar(nome).0];
        if vaga.nome.take_if(|n| n.recebe.is_none() && n.envia.is_none()).is_some() {
            vaga.geracao = vaga.geracao.wrapping_add(4);
        }
    }

    /// O nome desta porta aqui, se tiver um.
    fn nome_de(&self, direito: &Direito) -> Option<u32> {
        let vaga = |v: &Vaga| v.nome.as_ref().is_some_and(|n| n.e_de(direito));
        let posicao = self.0.iter().position(vaga)?;
        Some((posicao as u32) << 8 | self.0[posicao].geracao as u32)
    }

    /// Guarda um direito e diz com que nome ficou.
    pub fn guardar(&mut self, direito: Direito) -> Result<u32, Erro> {
        if !direito.viva() {
            return Ok(MORTA);
        }
        let conhecida = if direito.tipo() == Tipo::UmaVez { None } else { self.nome_de(&direito) };
        let nome = match conhecida {
            Some(nome) => nome,
            None => {
                // A posição 0 fica vazia: "nenhuma" não pode ser o nome de uma.
                let livre = (1..MAXIMO).find(|&i| self.0[i].nome.is_none());
                let posicao = livre.ok_or(Erro::SemEspaco)?;
                (posicao as u32) << 8 | self.0[posicao].geracao as u32
            }
        };
        self.por(nome, direito);
        Ok(nome)
    }

    /// Guarda um direito com um nome que está vago ou já é desta porta.
    fn por(&mut self, nome: u32, direito: Direito) {
        let (posicao, geracao) = separar(nome);
        let vaga = &mut self.0[posicao];
        vaga.geracao = geracao;
        let guardado = vaga.nome.get_or_insert(Nome { recebe: None, envia: None, vezes: 0 });
        if matches!(direito.tipo(), Tipo::Receber | Tipo::Conjunto) {
            direito.chegar();
            guardado.recebe = Some(direito);
        } else {
            guardado.vezes = guardado.vezes.saturating_add(1);
            guardado.envia.get_or_insert(direito);
        }
    }

    /// `mach_port_insert_right`: dá a um nome um direito tirado de outro.
    pub fn inserir(&mut self, nome: u32, de: u32, modo: Modo) -> Result<(), Erro> {
        let (posicao, geracao) = separar(nome);
        if geracao & 3 != 3 || !(1..MAXIMO).contains(&posicao) {
            return Err(Erro::ValorInvalido);
        }
        let direito = self.retirar(de, modo)?.ok_or(Erro::PortaMorta)?;
        let conhecida = if direito.tipo() == Tipo::UmaVez { None } else { self.nome_de(&direito) };
        match conhecida {
            Some(conhecida) if conhecida != nome => return Err(Erro::JaTemNome),
            None if self.0[posicao].nome.is_some() => return Err(Erro::JaExiste),
            _ => {}
        }
        self.por(nome, direito);
        Ok(())
    }

    /// A tarefa pode passar adiante este direito, deste modo? Diz também se a
    /// porta está viva.
    pub fn conferir(&mut self, nome: u32, modo: Modo) -> Result<bool, Erro> {
        let guardado = self.achar(nome)?;
        let pode = match modo {
            Modo::MoverReceber | Modo::Criar | Modo::CriarUmaVez => guardado.tem(Tipo::Receber),
            _ if guardado.morto() => return Ok(false),
            Modo::MoverEnviar | Modo::Copiar => guardado.tem(Tipo::Enviar),
            Modo::MoverUmaVez => guardado.tem(Tipo::UmaVez),
        };
        if pode { Ok(true) } else { Err(Erro::DireitoInvalido) }
    }

    /// Tira da tarefa um direito para passar adiante, ou cria um, conforme o
    /// modo. `None`: a porta já morreu.
    pub fn retirar(&mut self, nome: u32, modo: Modo) -> Result<Option<Direito>, Erro> {
        let viva = self.conferir(nome, modo)?;
        let guardado = self.achar(nome)?;
        if modo == Modo::MoverReceber {
            let direito = guardado.recebe.take();
            self.arrumar(nome);
            return Ok(direito);
        }
        let origem = guardado.recebe.as_ref().or(guardado.envia.as_ref());
        let mut direito = None;
        if viva {
            direito = origem.map(|d| d.para_enviar(modo.resultado()));
        }
        match modo {
            // Nada se perdeu: o direito que sai é o mesmo que entrou.
            Modo::MoverUmaVez if viva => guardado.envia.take().into_iter().for_each(Direito::usado),
            Modo::MoverEnviar | Modo::MoverUmaVez => guardado.somar(-1)?,
            _ => {}
        }
        self.arrumar(nome);
        Ok(direito)
    }

    /// `mach_port_deallocate`: larga um direito, desde que não seja o de receber.
    pub fn largar(&mut self, nome: u32) -> Result<(), Erro> {
        let guardado = self.achar(nome)?;
        if guardado.tem(Tipo::Conjunto) {
            guardado.recebe = None;
            self.arrumar(nome);
            return Ok(());
        }
        if guardado.envia.is_none() {
            return Err(Erro::DireitoInvalido);
        }
        guardado.somar(-1)?;
        self.arrumar(nome);
        Ok(())
    }

    /// `mach_port_mod_refs`: muda quantos direitos de um tipo a tarefa tem.
    pub fn somar(&mut self, nome: u32, qual: u32, diferenca: i32) -> Result<(), Erro> {
        const ENVIAR: u32 = 0;
        const RECEBER: u32 = 1;
        const UMA_VEZ: u32 = 2;
        const CONJUNTO: u32 = 3;
        const NOME_MORTO: u32 = 4;
        const QUANTOS_TIPOS: u32 = 6;
        if qual >= QUANTOS_TIPOS {
            return Err(Erro::ValorInvalido);
        }
        let guardado = self.achar(nome)?;
        let tem = match qual {
            ENVIAR => guardado.tem(Tipo::Enviar),
            RECEBER => guardado.tem(Tipo::Receber),
            UMA_VEZ => guardado.tem(Tipo::UmaVez),
            CONJUNTO => guardado.tem(Tipo::Conjunto),
            NOME_MORTO => guardado.morto(),
            _ => false, // etiquetas não existem aqui
        };
        if !tem {
            return Err(Erro::DireitoInvalido);
        }
        // Dos que são únicos só se pode abrir mão.
        if matches!(qual, RECEBER | UMA_VEZ | CONJUNTO) && !matches!(diferenca, -1..=0) {
            return Err(Erro::ValorInvalido);
        }
        match (qual, diferenca) {
            (_, 0) => {}
            (RECEBER | CONJUNTO, _) => guardado.recebe = None,
            _ => guardado.somar(diferenca)?,
        }
        self.arrumar(nome);
        Ok(())
    }

    /// Para receber mensagens da porta, ou do conjunto, que tem este nome.
    pub fn recepcao(&mut self, nome: u32) -> Result<Recepcao, Erro> {
        let recebe = self.achar(nome)?.recebe.as_ref();
        recebe.map(Direito::recepcao).ok_or(Erro::DireitoInvalido)
    }

    /// O nome da porta em que `recepcao` achou algo.
    pub fn nome_de_quem_recebe(&self, recepcao: Recepcao) -> u32 {
        let vaga = |v: &Vaga| {
            let nome = v.nome.as_ref();
            nome.and_then(|n| n.recebe.as_ref()).is_some_and(|d| recepcao.e_de(d))
        };
        let posicao = self.0.iter().position(vaga).expect("só recebe quem tem o direito");
        (posicao as u32) << 8 | self.0[posicao].geracao as u32
    }

    /// Uma porta e um conjunto, pelos nomes.
    fn porta_e_conjunto(&mut self, porta: u32, conjunto: u32) -> Result<[&Direito; 2], Erro> {
        if [porta, conjunto].iter().any(|&nome| nome == NENHUMA || nome == MORTA) {
            return Err(Erro::DireitoInvalido);
        }
        for (nome, tipo) in [(porta, Tipo::Receber), (conjunto, Tipo::Conjunto)] {
            if !self.achar(nome)?.tem(tipo) {
                return Err(Erro::DireitoInvalido);
            }
        }
        let recebe = |nome| {
            let vaga = &self.0[separar(nome).0];
            vaga.nome.as_ref().and_then(|n| n.recebe.as_ref()).expect("acabamos de conferir")
        };
        Ok([recebe(porta), recebe(conjunto)])
    }

    /// `mach_port_insert_member`.
    pub fn entrar(&mut self, porta: u32, conjunto: u32) -> Result<(), Erro> {
        let [porta, conjunto] = self.porta_e_conjunto(porta, conjunto)?;
        if porta.entrar(conjunto) { Ok(()) } else { Err(Erro::JaNoConjunto) }
    }

    /// `mach_port_extract_member`.
    pub fn sair(&mut self, porta: u32, conjunto: u32) -> Result<(), Erro> {
        let [porta, conjunto] = self.porta_e_conjunto(porta, conjunto)?;
        if porta.sair(conjunto) { Ok(()) } else { Err(Erro::ForaDoConjunto) }
    }

    /// Faz `acao` com o direito de receber que tem este nome.
    pub fn com_quem_recebe<R>(
        &mut self,
        nome: u32,
        acao: impl FnOnce(&Direito) -> R,
    ) -> Result<R, Erro> {
        let guardado = self.achar(nome)?;
        let recebe = guardado.recebe.as_ref().filter(|d| d.tipo() == Tipo::Receber);
        recebe.map(acao).ok_or(Erro::DireitoInvalido)
    }

    /// Este nome é desta porta?
    pub fn corresponde(&mut self, nome: u32, direito: &Direito) -> bool {
        self.achar(nome).is_ok_and(|n| n.e_de(direito))
    }
}
