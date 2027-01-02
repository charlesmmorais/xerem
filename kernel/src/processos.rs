//! Processos: a visão Unix de um programa em execução.
//!
//! O Mach conhece tarefas e threads. O BSD põe por cima o que o Unix espera:
//! números, pais e filhos, arquivos abertos e um código de saída.

use crate::argumentos::Argumentos;
use crate::arquivos::{self, Descritores};
use crate::cpu;
use crate::excecoes::{self, Quadro};
use crate::mach::Portas;
use crate::macho;
use crate::memoria::tabelas;
use crate::portas::Direito;
use crate::tarefas::Tarefa;
use crate::threads::{self, Aguardada, Evento};
use crate::unico::Unico;
use core::fmt;

pub type Pid = u32;

/// Pai dos programas que o kernel inicia e dos que ficaram órfãos.
pub const KERNEL: Pid = 0;

/// Como um processo terminou.
#[derive(Clone, Copy)]
pub enum Fim {
    /// Chamou `exit` com este código.
    Saiu(u8),
    /// O kernel o encerrou, com este sinal.
    Sinal(u8),
}

impl Fim {
    /// O formato que `wait4` entrega ao pai.
    pub fn status(self) -> u32 {
        match self {
            Self::Saiu(codigo) => (codigo as u32) << 8,
            Self::Sinal(sinal) => sinal as u32,
        }
    }
}

impl fmt::Display for Fim {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Saiu(codigo) => write!(f, "saiu {codigo}"),
            Self::Sinal(sinal) => write!(f, "sinal {sinal}"),
        }
    }
}

#[derive(Debug)]
#[allow(dead_code)] // o motivo só aparece na mensagem, via Debug
pub enum Erro {
    NaoExiste,
    Arquivo(macho::Erro),
    Memoria(tabelas::Erro),
    /// Já há processos demais.
    SemVaga,
}

impl From<macho::Erro> for Erro {
    fn from(erro: macho::Erro) -> Self {
        Self::Arquivo(erro)
    }
}

impl From<tabelas::Erro> for Erro {
    fn from(erro: tabelas::Erro) -> Self {
        Self::Memoria(erro)
    }
}

struct Processo {
    pid: Pid,
    pai: Pid,
    tarefa: Tarefa,
    descritores: Descritores,
    /// Estado em que a thread dele entra no programa pela primeira vez.
    inicio: Quadro,
    /// Falta só no instante entre entrar na lista e a thread ser criada.
    thread: Option<Aguardada>,
    /// Preenchido quando ele termina. Até o pai perguntar, o processo continua
    /// na lista só para guardar esta resposta: é um *zumbi*.
    fim: Option<Fim>,
}

/// Menos do que threads, para sempre haver pilha para cada um.
const MAXIMO: usize = 24;

struct Lista {
    processos: [Option<Processo>; MAXIMO],
    ultimo_pid: Pid,
}

static LISTA: Unico<Lista> =
    Unico::novo(Lista { processos: [const { None }; MAXIMO], ultimo_pid: 0 });

impl Lista {
    fn iter_mut(&mut self) -> impl Iterator<Item = &mut Processo> {
        self.processos.iter_mut().flatten()
    }

    /// Dá um número ao processo novo e cria a thread dele. `inicio` recebe o
    /// número e diz em que estado ele começa. Em caso de erro, nada fica.
    fn incluir(
        &mut self,
        pai: Pid,
        tarefa: Tarefa,
        descritores: Descritores,
        inicio: impl FnOnce(Pid) -> Quadro,
    ) -> Result<Pid, Erro> {
        let vaga = self.processos.iter_mut().find(|p| p.is_none()).expect("quem chamou conferiu");
        let thread = match threads::criar(tarefa.raiz(), threads::NORMAL, comecar, 0) {
            Ok(thread) => Some(thread),
            Err(erro) => {
                tarefa.terminar();
                return Err(erro.into());
            }
        };
        self.ultimo_pid += 1;
        let pid = self.ultimo_pid;
        let inicio = inicio(pid);
        *vaga = Some(Processo { pid, pai, tarefa, descritores, inicio, thread, fim: None });
        Ok(pid)
    }

    fn tem_vaga(&self) -> bool {
        self.processos.iter().any(Option::is_none)
    }
}

/// Executa `acao` sobre o processo que está rodando.
///
/// Como no XNU, a thread leva à tarefa, e a tarefa ao processo.
fn com_atual<R>(acao: impl FnOnce(&mut Processo) -> R) -> R {
    let raiz = threads::raiz_atual();
    LISTA.usar(|lista| {
        let atual = lista.iter_mut().find(|p| p.fim.is_none() && p.tarefa.raiz() == raiz);
        acao(atual.expect("a tarefa atual tem um processo"))
    })
}

/// Primeira e única função de kernel da thread de um processo.
extern "C" fn comecar(_: u64) {
    let inicio = com_atual(|p| p.inicio);
    excecoes::entrar_no_programa(&inicio)
}

pub fn pid() -> Pid {
    com_atual(|p| p.pid)
}

pub fn pid_do_pai() -> Pid {
    com_atual(|p| p.pai)
}

/// Os arquivos abertos do processo atual.
pub fn com_descritores<R>(acao: impl FnOnce(&mut Descritores) -> R) -> R {
    com_atual(|p| acao(&mut p.descritores))
}

pub fn com_tarefa<R>(acao: impl FnOnce(&mut Tarefa) -> R) -> R {
    com_atual(|p| acao(&mut p.tarefa))
}

/// As portas da tarefa atual.
pub fn com_portas<R>(acao: impl FnOnce(&mut Portas) -> R) -> R {
    com_tarefa(|t| acao(t.portas()))
}

/// As portas da tarefa que esta porta representa. `None` se ela já terminou.
pub fn com_portas_de<R>(porta: &Direito, acao: impl FnOnce(&mut Portas) -> R) -> Option<R> {
    LISTA.usar(|lista| {
        let mut portas = lista.iter_mut().filter(|p| p.fim.is_none()).map(|p| p.tarefa.portas());
        portas.find(|p| p.representadas_por(porta)).map(acao)
    })
}

/// Inicia um programa em nome do kernel e espera que ele termine, junto com
/// todos os que deixar órfãos.
pub fn executar(caminho: &str, descritores: Descritores) -> Result<Fim, Erro> {
    let argumentos = Argumentos::do_kernel(caminho).ok_or(tabelas::Erro::SemMemoria)?;
    let (tarefa, inicio) = carregar(caminho, &argumentos)?;
    drop(argumentos);
    let pid = LISTA.usar(|lista| lista.incluir(KERNEL, tarefa, descritores, |_| inicio))?;

    let mut resultado = None;
    while let Ok(Some((qual, fim))) = esperar_filho(KERNEL, None, true) {
        recolher(qual);
        if qual == pid {
            resultado = Some(fim);
        }
    }
    Ok(resultado.expect("o programa era filho do kernel"))
}

/// `fork`: cria uma cópia do processo atual, que continua do mesmo ponto.
/// Devolve o número do filho, e nunca roda no filho: ele já começa fora daqui.
pub fn duplicar(quadro: &Quadro) -> Result<Pid, Erro> {
    let raiz = threads::raiz_atual();
    LISTA.usar(|lista| {
        if !lista.tem_vaga() {
            return Err(Erro::SemVaga);
        }
        let pai = lista.iter_mut().find(|p| p.fim.is_none() && p.tarefa.raiz() == raiz);
        let pai = pai.expect("a tarefa atual tem um processo");
        let (pid_do_pai, tarefa) = (pai.pid, pai.tarefa.duplicar()?);
        let descritores = pai.descritores.duplicar();
        // A única diferença entre os dois é o que `fork` responde.
        lista.incluir(pid_do_pai, tarefa, descritores, |pid| quadro.respondendo(pid as u64, 1))
    })
}

/// `execve`: troca o programa do processo atual. O número, o pai e os arquivos
/// abertos continuam os mesmos. Em caso de erro, nada muda.
pub fn trocar(caminho: &str, argumentos: &Argumentos) -> Result<Quadro, Erro> {
    let (mut nova, inicio) = carregar(caminho, argumentos)?;
    com_tarefa(|velha| nova.herdar(velha));
    // Deste ponto em diante não há como falhar. Entre trocar a tarefa na lista
    // e na thread, ninguém pode procurar o processo atual.
    let velha = cpu::sem_interrupcoes(|| {
        let raiz = nova.raiz();
        let velha = com_atual(|p| core::mem::replace(&mut p.tarefa, nova));
        threads::mudar_de_tarefa(raiz);
        velha
    });
    velha.terminar();
    Ok(inicio)
}

/// Encerra o processo atual. A memória dele fica para quem o esperar devolver,
/// porque esta função ainda roda com as tabelas de páginas dele.
pub fn encerrar_atual(fim: Fim) -> ! {
    // Fechar um tubo pode acordar outra thread, mas não troca de thread.
    drop(com_descritores(core::mem::take));

    let (pai, portas) = cpu::sem_interrupcoes(|| {
        let (pid, pai) = com_atual(|p| (p.pid, p.pai));
        LISTA.usar(|lista| {
            for processo in lista.iter_mut() {
                if processo.pai == pid {
                    processo.pai = KERNEL;
                }
            }
        });
        // As portas saem da lista agora, mas morrem depois: isso pode levar tempo.
        let portas = com_atual(|p| {
            p.fim = Some(fim);
            p.tarefa.fechar_portas()
        });
        (pai, portas)
    });
    drop(portas);
    threads::acordar(Evento::Filho(pai));
    threads::acordar(Evento::Filho(KERNEL)); // pode ter herdado um zumbi
    threads::terminar()
}

/// Não há filho como o pedido, nem vivo nem zumbi.
pub struct SemFilhos;

/// Espera um filho de `pai` terminar e diz como acabou. Ele continua na lista
/// até alguém chamar `recolher`. Sem `bloquear`, devolve `None` se nenhum
/// terminou ainda.
pub fn esperar_filho(
    pai: Pid,
    qual: Option<Pid>,
    bloquear: bool,
) -> Result<Option<(Pid, Fim)>, SemFilhos> {
    let mut resposta = Err(SemFilhos);
    let mut procurar = || {
        resposta = LISTA.usar(|lista| {
            let mut filhos =
                lista.iter_mut().filter(|p| p.pai == pai && qual.is_none_or(|q| p.pid == q));
            let mut algum = false;
            let zumbi = filhos.find_map(|p| {
                algum = true;
                p.fim.map(|fim| (p.pid, fim))
            });
            if algum { Ok(zumbi) } else { Err(SemFilhos) }
        });
        !matches!(resposta, Ok(None))
    };
    if bloquear {
        threads::esperar(Evento::Filho(pai), procurar);
    } else {
        procurar();
    }
    resposta
}

/// Retira um zumbi da lista e devolve o que ele ainda ocupava.
pub fn recolher(pid: Pid) {
    let zumbi = LISTA.usar(|lista| {
        let vaga = lista.processos.iter_mut().find_map(|p| p.take_if(|p| p.pid == pid));
        vaga.expect("só o pai recolhe um filho, e uma vez")
    });
    threads::esperar_fim(zumbi.thread.expect("todo processo na lista tem uma thread"));
    zumbi.tarefa.terminar();
}

/// Põe um programa em uma tarefa nova e devolve o estado em que ele começa.
fn carregar(caminho: &str, argumentos: &Argumentos) -> Result<(Tarefa, Quadro), Erro> {
    let arquivo = arquivos::achar(caminho).ok_or(Erro::NaoExiste)?;
    let mut tarefa = Tarefa::nova()?;
    match preparar(&mut tarefa, arquivo, argumentos) {
        Ok(inicio) => Ok((tarefa, inicio)),
        Err(erro) => {
            tarefa.terminar(); // devolve o que já tinha sido carregado
            Err(erro)
        }
    }
}

fn preparar(tarefa: &mut Tarefa, arquivo: &[u8], argumentos: &Argumentos) -> Result<Quadro, Erro> {
    let entrada = macho::ler(arquivo, |s| {
        tarefa.alocar(s.endereco, s.tamanho, s.conteudo, s.permissao).map_err(Erro::from)
    })?;
    let pilha = argumentos.montar_pilha(tarefa)?;
    Ok(Quadro::de_programa(entrada, pilha))
}
