//! Arquivos abertos: um número que o programa usa para ler e escrever.
//!
//! São duas tabelas. Cada processo tem os seus *descritores*, que só apontam
//! para a tabela de *abertos*, comum a todos. É nela que está a posição de
//! leitura. Por isso pai e filho, depois de um `fork`, andam juntos no arquivo.

use crate::excecoes::{copiar_do_usuario, copiar_para_o_usuario};
use crate::memoria::Virtual;
use crate::tubos::{self, Tubo};
use crate::unico::Unico;
use crate::{limine, serial, terminal};

/// Erros na numeração do BSD, que o programa recebe como `errno`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Erro {
    NaoExiste = 2,      // ENOENT
    ListaGrande = 7,    // E2BIG
    NaoExecutavel = 8,  // ENOEXEC
    Descritor = 9,      // EBADF
    SemFilhos = 10,     // ECHILD
    SemMemoria = 12,    // ENOMEM
    Endereco = 14,      // EFAULT
    Argumento = 22,     // EINVAL
    SistemaCheio = 23,  // ENFILE
    AbertosDemais = 24, // EMFILE
    SemPosicao = 29,    // ESPIPE
    SoLeitura = 30,     // EROFS
    SemLeitor = 32,     // EPIPE
    TenteDepois = 35,   // EAGAIN
    NomeComprido = 63,  // ENAMETOOLONG
}

#[derive(Clone, Copy)]
enum Objeto {
    Terminal,
    /// `/dev/null`: sempre vazio, e engole tudo.
    Nada,
    Arquivo {
        conteudo: &'static [u8],
        posicao: u64,
    },
    TuboLeitura(Tubo),
    TuboEscrita(Tubo),
}

struct Aberto {
    objeto: Objeto,
    /// Quantos descritores apontam para cá, somando todos os processos.
    usos: u32,
}

const MAXIMO_DE_ABERTOS: usize = 64;
static ABERTOS: Unico<[Option<Aberto>; MAXIMO_DE_ABERTOS]> =
    Unico::novo([const { None }; MAXIMO_DE_ABERTOS]);

/// Posição na tabela de abertos.
#[derive(Clone, Copy)]
pub struct Referencia(usize);

impl Referencia {
    fn nova(objeto: Objeto) -> Result<Self, Erro> {
        ABERTOS.usar(|abertos| {
            let vaga = abertos.iter().position(Option::is_none).ok_or(Erro::SistemaCheio)?;
            abertos[vaga] = Some(Aberto { objeto, usos: 1 });
            Ok(Self(vaga))
        })
    }

    fn usar<R>(self, acao: impl FnOnce(&mut Aberto) -> R) -> R {
        ABERTOS.usar(|abertos| acao(abertos[self.0].as_mut().expect("há um descritor para cá")))
    }

    fn objeto(self) -> Objeto {
        self.usar(|a| a.objeto)
    }

    fn mais_um(self) -> Self {
        self.usar(|a| a.usos += 1);
        self
    }

    fn fechar(self) {
        let ultimo = ABERTOS.usar(|abertos| {
            let aberto = abertos[self.0].as_mut().expect("há um descritor para cá");
            aberto.usos -= 1;
            if aberto.usos == 0 { abertos[self.0].take() } else { None }
        });
        match ultimo.map(|a| a.objeto) {
            Some(Objeto::TuboLeitura(tubo)) => tubo.fechar_leitura(),
            Some(Objeto::TuboEscrita(tubo)) => tubo.fechar_escrita(),
            _ => {}
        }
    }
}

const MAXIMO_DE_DESCRITORES: usize = 16;

/// Os arquivos abertos de um processo. O número é a posição nesta lista.
#[derive(Default)]
pub struct Descritores([Option<Referencia>; MAXIMO_DE_DESCRITORES]);

/// Fecha o que sobrar, seja qual for o motivo de a lista deixar de existir.
impl Drop for Descritores {
    fn drop(&mut self) {
        self.0.iter_mut().filter_map(Option::take).for_each(Referencia::fechar);
    }
}

impl Descritores {
    /// Entrada, saída e erros no terminal.
    pub fn com_terminal() -> Self {
        Self::padrao(Objeto::Terminal)
    }

    /// Saída e erros no terminal, e nada na entrada.
    pub fn sem_entrada() -> Self {
        Self::padrao(Objeto::Nada)
    }

    fn padrao(entrada: Objeto) -> Self {
        let mut novos = Self::default();
        let terminal = Referencia::nova(Objeto::Terminal).expect("há vagas no começo");
        novos.0[0] = Some(Referencia::nova(entrada).expect("há vagas no começo"));
        novos.0[1] = Some(terminal);
        novos.0[2] = Some(terminal.mais_um());
        novos
    }

    /// Para o filho de um `fork`.
    pub fn duplicar(&self) -> Self {
        Self(self.0.map(|d| d.map(Referencia::mais_um)))
    }

    pub fn achar(&self, numero: u64) -> Result<Referencia, Erro> {
        let posicao = usize::try_from(numero as i32).map_err(|_| Erro::Descritor)?;
        self.0.get(posicao).copied().flatten().ok_or(Erro::Descritor)
    }

    /// Dá ao arquivo o menor número livre, como o Unix promete.
    fn incluir(&mut self, referencia: Referencia) -> Result<u64, Erro> {
        let vaga = self.0.iter().position(Option::is_none).ok_or(Erro::AbertosDemais)?;
        self.0[vaga] = Some(referencia);
        Ok(vaga as u64)
    }

    pub fn abrir(&mut self, caminho: &str, modo: u64) -> Result<u64, Erro> {
        const MODO_DE_ACESSO: u64 = 3;
        const SO_LER: u64 = 0;
        const CRIAR: u64 = 0x200;
        let escrever = modo & MODO_DE_ACESSO != SO_LER;
        let objeto = match (caminho, achar(caminho)) {
            ("/dev/null", _) => Objeto::Nada,
            (_, Some(_)) if escrever => return Err(Erro::SoLeitura),
            (_, Some(conteudo)) => Objeto::Arquivo { conteudo, posicao: 0 },
            (_, None) if modo & CRIAR != 0 => return Err(Erro::SoLeitura),
            (_, None) => return Err(Erro::NaoExiste),
        };
        let referencia = Referencia::nova(objeto)?;
        self.incluir(referencia).inspect_err(|_| referencia.fechar())
    }

    pub fn fechar(&mut self, numero: u64) -> Result<(), Erro> {
        self.achar(numero)?.fechar();
        self.0[numero as usize] = None;
        Ok(())
    }

    /// `dup2`: faz `para` ser o mesmo arquivo que `de`.
    pub fn copiar(&mut self, de: u64, para: u64) -> Result<u64, Erro> {
        let origem = self.achar(de)?;
        let destino = self.0.get_mut(para as u32 as usize).ok_or(Erro::Descritor)?;
        if de as u32 != para as u32 {
            // Primeiro a cópia nova, para o arquivo não fechar no meio da troca.
            let velho = destino.replace(origem.mais_um());
            if let Some(velho) = velho {
                velho.fechar();
            }
        }
        Ok(para as u32 as u64)
    }

    /// Cria um tubo e devolve (leitura, escrita).
    pub fn criar_tubo(&mut self) -> Result<(u64, u64), Erro> {
        if self.0.iter().filter(|d| d.is_none()).count() < 2 {
            return Err(Erro::AbertosDemais);
        }
        let tubo = tubos::criar()?;
        let leitura = Referencia::nova(Objeto::TuboLeitura(tubo)).inspect_err(|_| {
            tubo.fechar_leitura();
            tubo.fechar_escrita();
        })?;
        let escrita = Referencia::nova(Objeto::TuboEscrita(tubo)).inspect_err(|_| {
            leitura.fechar();
            tubo.fechar_escrita();
        })?;
        Ok((self.incluir(leitura)?, self.incluir(escrita)?))
    }
}

/// O conteúdo de um arquivo. Por enquanto só existem os que o bootloader
/// carregou, na pasta `/xerem`, e ninguém pode alterá-los.
pub fn achar(caminho: &str) -> Option<&'static [u8]> {
    let nome = caminho.strip_prefix("/xerem/")?;
    limine::arquivos().find(|a| a.nome == nome).map(|a| a.conteudo)
}

/// Lê até `tamanho` bytes para a memória do programa. Zero é o fim do arquivo.
pub fn ler(de: Referencia, destino: Virtual, tamanho: u64) -> Result<u64, Erro> {
    let copiar = |bytes: &[u8]| {
        copiar_para_o_usuario(bytes, destino).map_err(|_| Erro::Endereco)?;
        Ok(bytes.len() as u64)
    };
    match de.objeto() {
        Objeto::Nada => Ok(0),
        Objeto::Arquivo { conteudo, posicao } => {
            let inicio = posicao.min(conteudo.len() as u64) as usize;
            let quantos = tamanho.min((conteudo.len() - inicio) as u64) as usize;
            let lidos = copiar(&conteudo[inicio..][..quantos])?;
            de.usar(|a| {
                if let Objeto::Arquivo { posicao, .. } = &mut a.objeto {
                    *posicao += lidos;
                }
            });
            Ok(lidos)
        }
        // Estes dois podem dormir até haver o que ler. Um pedido grande recebe
        // só o que já chegou, e o programa pede de novo.
        Objeto::Terminal | Objeto::TuboLeitura(_) => {
            let mut copia = [0; 256];
            let limite = tamanho.min(copia.len() as u64) as usize;
            let lidos = match de.objeto() {
                Objeto::TuboLeitura(tubo) => tubo.ler(&mut copia[..limite]),
                _ => terminal::ler(&mut copia[..limite]),
            };
            copiar(&copia[..lidos])
        }
        Objeto::TuboEscrita(_) => Err(Erro::Descritor),
    }
}

/// Escreve `tamanho` bytes da memória do programa.
pub fn escrever(em: Referencia, origem: Virtual, tamanho: u64) -> Result<u64, Erro> {
    let objeto = em.objeto();
    match objeto {
        Objeto::Nada => return Ok(tamanho),
        Objeto::Arquivo { .. } | Objeto::TuboLeitura(_) => return Err(Erro::Descritor),
        Objeto::Terminal | Objeto::TuboEscrita(_) => {}
    }
    // Copia aos poucos: o tamanho é o programa quem escolhe, e a pilha é nossa.
    let mut copia = [0; 256];
    let mut feito = 0;
    while feito < tamanho {
        let quantos = (tamanho - feito).min(copia.len() as u64);
        let pedaco = &mut copia[..quantos as usize];
        let de_onde = Virtual(origem.0.wrapping_add(feito));
        copiar_do_usuario(de_onde, pedaco).map_err(|_| Erro::Endereco)?;
        match objeto {
            Objeto::TuboEscrita(tubo) => tubo.escrever(pedaco).map_err(|_| Erro::SemLeitor)?,
            _ => serial::escrever(pedaco),
        }
        feito += quantos;
    }
    Ok(tamanho)
}

/// `lseek`: muda a posição de leitura e devolve a nova.
pub fn mover(aberto: Referencia, distancia: i64, a_partir: u64) -> Result<u64, Erro> {
    aberto.usar(|a| {
        let Objeto::Arquivo { conteudo, posicao } = &mut a.objeto else {
            return Err(Erro::SemPosicao);
        };
        let base = match a_partir {
            0 => 0,
            1 => *posicao,
            2 => conteudo.len() as u64,
            _ => return Err(Erro::Argumento),
        };
        // Passar do fim é permitido; voltar além do começo, não.
        let nova = (base as i64).checked_add(distancia).filter(|&p| p >= 0);
        *posicao = nova.ok_or(Erro::Argumento)? as u64;
        Ok(*posicao)
    })
}
