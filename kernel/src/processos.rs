//! Processos: a visão Unix de um programa em execução.
//!
//! O Mach conhece tarefas e threads. O BSD põe por cima o que o Unix espera: um
//! programa vindo de um arquivo, com argumentos, que termina com um código.

use crate::excecoes::{self, Quadro};
use crate::macho;
use crate::memoria::{Fisico, PAGINA, Virtual, tabelas, tabelas::Permissao};
use crate::tarefas::Tarefa;
use crate::threads;
use crate::unico::Unico;

/// Como um processo terminou.
#[derive(Clone, Copy)]
pub enum Fim {
    /// Chamou `exit` com este código.
    Saiu(u8),
    /// O kernel o encerrou, com este sinal.
    Sinal(u8),
}

impl Fim {
    /// Um número só, do jeito que um shell mostra em `$?`.
    pub fn codigo(self) -> u32 {
        match self {
            Self::Saiu(codigo) => codigo as u32,
            Self::Sinal(sinal) => 128 + sinal as u32,
        }
    }
}

#[derive(Debug)]
#[allow(dead_code)] // o motivo só aparece na mensagem, via Debug
pub enum Erro {
    Arquivo(macho::Erro),
    Memoria(tabelas::Erro),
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
    /// Tabelas de páginas da tarefa. É por elas que achamos o processo atual.
    raiz: Fisico,
    inicio: Quadro,
    fim: Option<Fim>,
}

static PROCESSOS: Unico<[Option<Processo>; 8]> = Unico::novo([const { None }; 8]);

/// Executa `acao` sobre o processo daquela tarefa.
fn usar<R>(raiz: Fisico, acao: impl FnOnce(&mut Processo) -> R) -> R {
    PROCESSOS.usar(|todos| {
        let processo = todos.iter_mut().flatten().find(|p| p.raiz == raiz);
        acao(processo.expect("a tarefa tem um processo"))
    })
}

/// Roda um programa até o fim.
pub fn executar(nome: &str, arquivo: &[u8]) -> Result<Fim, Erro> {
    let mut tarefa = Tarefa::nova()?;
    let inicio = match preparar(&mut tarefa, nome, arquivo) {
        Ok(inicio) => inicio,
        Err(erro) => {
            tarefa.terminar(); // devolve o que já tinha sido carregado
            return Err(erro);
        }
    };

    let raiz = tarefa.raiz();
    PROCESSOS.usar(|todos| {
        let vaga = todos.iter_mut().find(|p| p.is_none()).expect("processos demais");
        *vaga = Some(Processo { raiz, inicio, fim: None });
    });
    threads::esperar_fim(threads::criar(raiz, threads::NORMAL, comecar, 0));

    let processo = PROCESSOS.usar(|todos| {
        todos.iter_mut().find_map(|p| p.take_if(|p| p.raiz == raiz)).expect("ainda está na lista")
    });
    tarefa.terminar();
    Ok(processo.fim.expect("um processo só termina por `encerrar_atual`"))
}

/// Primeira e única função de kernel da thread de um processo.
extern "C" fn comecar(_: u64) {
    let inicio = usar(threads::raiz_atual(), |p| p.inicio);
    excecoes::entrar_no_programa(&inicio)
}

/// Encerra o processo que está rodando.
pub fn encerrar_atual(fim: Fim) -> ! {
    usar(threads::raiz_atual(), |p| p.fim = Some(fim));
    threads::terminar()
}

/// Põe o programa na memória e devolve o estado em que ele começa.
fn preparar(tarefa: &mut Tarefa, nome: &str, arquivo: &[u8]) -> Result<Quadro, Erro> {
    let entrada = macho::ler(arquivo, |s| {
        tarefa.alocar(s.endereco, s.tamanho, s.conteudo, s.permissao).map_err(Erro::from)
    })?;
    let pilha = montar_pilha(tarefa, nome)?;
    Ok(Quadro::de_programa(entrada, pilha))
}

/// Topo da pilha de um programa, o mesmo endereço que no XNU.
const PILHA_TOPO: u64 = 0x0000_7ff7_bff0_0000;
/// O XNU dá 8 MiB e só aloca o que for usado. Nós alocamos tudo, então damos menos.
const PILHA_TAMANHO: u64 = 16 * PAGINA;

/// Cria a pilha com o que o programa espera achar nela e devolve onde começa.
///
/// De baixo para cima: a quantidade de argumentos; o endereço de cada um; zero;
/// o de cada variável de ambiente (nenhuma); zero; o de cada texto que o kernel
/// quer passar; zero; e por fim os textos.
fn montar_pilha(tarefa: &mut Tarefa, nome: &str) -> Result<Virtual, tabelas::Erro> {
    const PREFIXO: &str = "executable_path=/xerem/";
    const ANTES_DO_CAMINHO: u64 = "executable_path=".len() as u64;
    const PALAVRAS: usize = 6;
    assert!(nome.len() < 256, "nome de programa comprido demais");

    // Montamos uma cópia da última página e a entregamos pronta à tarefa.
    let mut pagina = [0u8; PAGINA as usize];
    let base = PILHA_TOPO - PAGINA;

    let tamanho = (PREFIXO.len() + nome.len() + 1).next_multiple_of(8);
    let textos = pagina.len() - 16 - tamanho;
    pagina[textos..][..PREFIXO.len()].copy_from_slice(PREFIXO.as_bytes());
    pagina[textos + PREFIXO.len()..][..nome.len()].copy_from_slice(nome.as_bytes());

    // O argumento 0 é o caminho, que já está dentro do outro texto.
    let do_kernel = base + textos as u64;
    let caminho = do_kernel + ANTES_DO_CAMINHO;
    let palavras: [u64; PALAVRAS] = [1, caminho, 0, 0, do_kernel, 0];
    let inicio = textos - size_of_val(&palavras);
    for (lugar, palavra) in pagina[inicio..].as_chunks_mut().0.iter_mut().zip(palavras) {
        *lugar = palavra.to_le_bytes();
    }

    let vazia = PILHA_TAMANHO - PAGINA;
    tarefa.alocar(Virtual(PILHA_TOPO - PILHA_TAMANHO), vazia, &[], Permissao::Dados)?;
    tarefa.alocar(Virtual(base), PAGINA, &pagina, Permissao::Dados)?;
    Ok(Virtual(base + inicio as u64))
}
