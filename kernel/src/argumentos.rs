//! O que um programa recebe ao começar: argumentos e variáveis de ambiente.
//!
//! Os textos ficam em uma página, um depois do outro, cada um terminado em
//! zero. Ela vira o topo da pilha do programa novo, e os endereços vão na
//! página logo abaixo.

use crate::excecoes::{Recusa, copiar_do_usuario};
use crate::memoria::tabelas::{self, Permissao};
use crate::memoria::{Fisico, PAGINA, Virtual, fisica};
use crate::tarefas::Tarefa;

/// Topo da pilha de um programa, o mesmo endereço que no XNU.
const PILHA_TOPO: u64 = 0x0000_7ff7_bff0_0000;
/// O XNU dá 8 MiB e só aloca o que for usado. Nós alocamos tudo, então damos menos.
const PILHA_TAMANHO: u64 = 16 * PAGINA;

const PREFIXO: &str = "executable_path=";
/// Quantos textos cabem. O XNU aceita muito mais: o limite dele é 1 MiB.
const MAXIMO: usize = 120;

pub enum Erro {
    Endereco,
    Demais,
    SemMemoria,
}

impl From<Recusa> for Erro {
    fn from(_: Recusa) -> Self {
        Self::Endereco
    }
}

pub struct Argumentos {
    pagina: Fisico,
    usado: usize,
    argumentos: usize,
    ambiente: usize,
}

impl Drop for Argumentos {
    fn drop(&mut self) {
        // SAFETY: a página é só nossa, e este é o último uso.
        unsafe { fisica::liberar(self.pagina) };
    }
}

impl Argumentos {
    /// O primeiro texto é do kernel para o programa: onde está o executável.
    fn novo(caminho: &str) -> Option<Self> {
        let mut novo = Self { pagina: fisica::alocar()?, usado: 0, argumentos: 0, ambiente: 0 };
        let tamanho = PREFIXO.len() + caminho.len();
        let livre = novo.livre();
        livre[..PREFIXO.len()].copy_from_slice(PREFIXO.as_bytes());
        livre[PREFIXO.len()..tamanho].copy_from_slice(caminho.as_bytes());
        novo.usado = tamanho + 1; // a página veio zerada, e o zero marca o fim
        Some(novo)
    }

    /// Para os programas que o kernel inicia: só o próprio caminho.
    pub fn do_kernel(caminho: &str) -> Option<Self> {
        let mut novo = Self::novo(caminho)?;
        novo.livre()[..caminho.len()].copy_from_slice(caminho.as_bytes());
        novo.usado += caminho.len() + 1;
        novo.argumentos = 1;
        Some(novo)
    }

    /// Copia as listas que um programa passou a `execve`.
    pub fn do_usuario(caminho: &str, argv: Virtual, envp: Virtual) -> Result<Self, Erro> {
        let mut novo = Self::novo(caminho).ok_or(Erro::SemMemoria)?;
        novo.argumentos = novo.copiar_lista(argv)?;
        novo.ambiente = novo.copiar_lista(envp)?;
        Ok(novo)
    }

    /// Uma lista de endereços de textos, terminada em zero.
    fn copiar_lista(&mut self, lista: Virtual) -> Result<usize, Erro> {
        if lista.0 == 0 {
            return Ok(0);
        }
        for quantos in 0..MAXIMO {
            let mut endereco = [0; 8];
            copiar_do_usuario(Virtual(lista.0.wrapping_add(8 * quantos as u64)), &mut endereco)?;
            let endereco = u64::from_le_bytes(endereco);
            if endereco == 0 {
                return Ok(quantos);
            }
            let tamanho = copiar_texto(Virtual(endereco), self.livre())?.len();
            self.usado += tamanho + 1;
        }
        Err(Erro::Demais)
    }

    fn textos(&self) -> &[u8] {
        // SAFETY: a página é nossa e visível pela janela física.
        unsafe { core::slice::from_raw_parts(self.pagina.ponteiro(), PAGINA as usize) }
    }

    fn livre(&mut self) -> &mut [u8] {
        // SAFETY: a mesma página, com acesso exclusivo por causa do `&mut`.
        let pagina = unsafe {
            core::slice::from_raw_parts_mut(self.pagina.ponteiro::<u8>(), PAGINA as usize)
        };
        &mut pagina[self.usado..]
    }

    /// Cria a pilha com o que o programa espera achar nela e devolve onde começa.
    ///
    /// De baixo para cima: a quantidade de argumentos; o endereço de cada um;
    /// zero; o de cada variável de ambiente; zero; o do texto do kernel; zero; e
    /// por fim os textos.
    pub fn montar_pilha(&self, tarefa: &mut Tarefa) -> Result<Virtual, tabelas::Erro> {
        let base_dos_textos = PILHA_TOPO - PAGINA;
        let mut posicao = base_dos_textos;
        let mut enderecos = self.textos()[..self.usado].split_inclusive(|&b| b == 0).map(|texto| {
            let endereco = posicao;
            posicao += texto.len() as u64;
            endereco
        });
        let do_kernel = enderecos.next().expect("`novo` sempre põe este");

        // Cabe com folga em uma página: no máximo 2 x MAXIMO endereços e 5 extras.
        let mut palavras = [0u64; PAGINA as usize / 8];
        let quantas = 1 + self.argumentos + 1 + self.ambiente + 1 + 2;
        let inicio = palavras.len() - quantas;
        let (argumentos, resto) = palavras[inicio + 1..].split_at_mut(self.argumentos + 1);
        let (ambiente, apple) = resto.split_at_mut(self.ambiente + 1);
        // O `zip` termina antes da última posição de cada lista, que fica zero.
        argumentos[..self.argumentos].iter_mut().zip(&mut enderecos).for_each(|(l, e)| *l = e);
        ambiente[..self.ambiente].iter_mut().zip(&mut enderecos).for_each(|(l, e)| *l = e);
        apple[0] = do_kernel;
        palavras[inicio] = self.argumentos as u64;

        // SAFETY: uma lista de números vista como bytes, só para copiar.
        let bytes =
            unsafe { core::slice::from_raw_parts(palavras.as_ptr().cast(), PAGINA as usize) };
        let vazia = PILHA_TAMANHO - 2 * PAGINA;
        tarefa.alocar(Virtual(PILHA_TOPO - PILHA_TAMANHO), vazia, &[], Permissao::Dados)?;
        tarefa.alocar(Virtual(base_dos_textos - PAGINA), PAGINA, bytes, Permissao::Dados)?;
        tarefa.alocar(Virtual(base_dos_textos), PAGINA, self.textos(), Permissao::Dados)?;
        Ok(Virtual(base_dos_textos - 8 * quantas as u64))
    }
}

/// Copia um texto terminado em zero. O zero também precisa caber em `destino`,
/// mas não faz parte da resposta.
pub fn copiar_texto(origem: Virtual, destino: &mut [u8]) -> Result<&[u8], Erro> {
    for i in 0..destino.len() {
        copiar_do_usuario(Virtual(origem.0.wrapping_add(i as u64)), &mut destino[i..=i])?;
        if destino[i] == 0 {
            return Ok(&destino[..i]);
        }
    }
    Err(Erro::Demais)
}
