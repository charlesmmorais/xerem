//! Chamadas ao kernel: a única porta pela qual um programa pede algo.
//!
//! O número vai em rax. O byte alto é a classe: 1 é Mach, 2 é BSD. Os argumentos
//! vão em rdi, rsi, rdx, r10, r8 e r9.

use crate::argumentos::{self, Argumentos, copiar_texto};
use crate::arquivos::{self, Erro};
use crate::cpu;
use crate::excecoes::{Quadro, copiar_para_o_usuario};
use crate::mach;
use crate::memoria::Virtual;
use crate::processos::{self, Fim, com_descritores};

/// O que pôr nos registradores do programa quando a chamada dá certo.
enum Resposta {
    Valor(u64),
    /// Algumas chamadas respondem duas coisas; a segunda vai em rdx.
    Dois(u64, u64),
    /// O quadro já está como deve, porque o programa agora é outro.
    Pronto,
}
use Resposta::{Dois, Pronto, Valor};

/// O maior caminho que aceitamos.
const CAMINHO: usize = 256;

pub fn tratar(quadro: &mut Quadro) {
    // Daqui em diante, o relógio pode interromper a chamada como qualquer
    // outro código do kernel.
    cpu::ligar_interrupcoes();

    match atender(quadro) {
        Ok(Valor(valor)) => *quadro = quadro.respondendo(valor, 0),
        Ok(Dois(primeiro, segundo)) => *quadro = quadro.respondendo(primeiro, segundo),
        Ok(Pronto) => {}
        // Escrever para ninguém ler encerra o programa. É o que faz parar o
        // primeiro de `programa | outro` quando o segundo termina antes.
        Err(Erro::SemLeitor) => processos::encerrar_atual(Fim::Sinal(SIGPIPE)),
        Err(erro) => quadro.recusar(erro as u64),
    }
}

const SIGSYS: u8 = 12;
const SIGPIPE: u8 = 13;

fn atender(quadro: &mut Quadro) -> Result<Resposta, Erro> {
    const CLASSE_MACH: u64 = 1;
    const CLASSE_BSD: u64 = 2;
    let (classe, numero) = (quadro.rax >> 24, quadro.rax & 0xff_ffff);
    match classe {
        CLASSE_BSD => {}
        // As do Mach só mexem em rax. Não há errno nem carry.
        CLASSE_MACH if let Some(codigo) = mach::atender(numero, quadro) => {
            quadro.rax = codigo as u64;
            return Ok(Pronto);
        }
        _ => processos::encerrar_atual(Fim::Sinal(SIGSYS)),
    }
    let (a, b, c) = (quadro.rdi, quadro.rsi, quadro.rdx);
    match numero {
        1 => processos::encerrar_atual(Fim::Saiu(a as u8)), // só o byte baixo conta
        2 => Ok(Dois(processos::duplicar(quadro)? as u64, 0)),
        3 => read(a, Virtual(b), c),
        4 => write(a, Virtual(b), c),
        5 => open(Virtual(a), b),
        6 => com_descritores(|d| d.fechar(a)).map(|()| Valor(0)),
        7 => wait4(a as i32, Virtual(b), c),
        20 => Ok(Valor(processos::pid() as u64)),
        39 => Ok(Valor(processos::pid_do_pai() as u64)),
        42 => com_descritores(|d| d.criar_tubo()).map(|(leitura, escrita)| Dois(leitura, escrita)),
        59 => {
            *quadro = execve(Virtual(a), Virtual(b), Virtual(c))?;
            Ok(Pronto)
        }
        90 => com_descritores(|d| d.copiar(a, b)).map(Valor),
        199 => {
            let aberto = com_descritores(|d| d.achar(a))?;
            arquivos::mover(aberto, b as i64, c).map(Valor)
        }
        _ => processos::encerrar_atual(Fim::Sinal(SIGSYS)),
    }
}

fn read(descritor: u64, destino: Virtual, tamanho: u64) -> Result<Resposta, Erro> {
    conferir_tamanho(tamanho)?;
    let aberto = com_descritores(|d| d.achar(descritor))?;
    arquivos::ler(aberto, destino, tamanho).map(Valor)
}

fn write(descritor: u64, origem: Virtual, tamanho: u64) -> Result<Resposta, Erro> {
    conferir_tamanho(tamanho)?;
    let aberto = com_descritores(|d| d.achar(descritor))?;
    arquivos::escrever(aberto, origem, tamanho).map(Valor)
}

fn conferir_tamanho(tamanho: u64) -> Result<(), Erro> {
    if tamanho > i32::MAX as u64 { Err(Erro::Argumento) } else { Ok(()) }
}

fn open(caminho: Virtual, modo: u64) -> Result<Resposta, Erro> {
    let mut copia = [0; CAMINHO];
    let caminho = copiar_caminho(caminho, &mut copia)?;
    com_descritores(|d| d.abrir(caminho, modo)).map(Valor)
}

fn wait4(pid: i32, status: Virtual, opcoes: u64) -> Result<Resposta, Erro> {
    const SEM_ESPERAR: u64 = 1;
    let qual = match pid {
        -1 => None,
        1.. => Some(pid as u32),
        _ => return Err(Erro::Argumento), // grupos de processos não existem aqui
    };
    let bloquear = opcoes & SEM_ESPERAR == 0;
    let achado = processos::esperar_filho(processos::pid(), qual, bloquear);
    let Some((pid, fim)) = achado.map_err(|_| Erro::SemFilhos)? else { return Ok(Valor(0)) };
    if status.0 != 0 {
        copiar_para_o_usuario(&fim.status().to_le_bytes(), status).map_err(|_| Erro::Endereco)?;
    }
    // Só agora o filho some. Se o endereço fosse ruim, o pai poderia repetir o
    // pedido sem perder a resposta, como no XNU.
    processos::recolher(pid);
    Ok(Valor(pid as u64))
}

fn execve(caminho: Virtual, argv: Virtual, envp: Virtual) -> Result<Quadro, Erro> {
    let mut copia = [0; CAMINHO];
    let caminho = copiar_caminho(caminho, &mut copia)?;
    arquivos::achar(caminho).ok_or(Erro::NaoExiste)?;
    let argumentos = Argumentos::do_usuario(caminho, argv, envp).map_err(|erro| match erro {
        argumentos::Erro::Endereco => Erro::Endereco,
        argumentos::Erro::Demais => Erro::ListaGrande,
        argumentos::Erro::SemMemoria => Erro::SemMemoria,
    })?;
    Ok(processos::trocar(caminho, &argumentos)?)
}

fn copiar_caminho(origem: Virtual, copia: &mut [u8]) -> Result<&str, Erro> {
    let bytes = copiar_texto(origem, copia).map_err(|erro| match erro {
        argumentos::Erro::Demais => Erro::NomeComprido,
        _ => Erro::Endereco,
    })?;
    // Todos os nossos caminhos são UTF-8, então outro qualquer não existe.
    core::str::from_utf8(bytes).map_err(|_| Erro::NaoExiste)
}

impl From<processos::Erro> for Erro {
    fn from(erro: processos::Erro) -> Self {
        match erro {
            processos::Erro::NaoExiste => Self::NaoExiste,
            processos::Erro::Arquivo(_) => Self::NaoExecutavel,
            processos::Erro::Memoria(_) => Self::SemMemoria,
            processos::Erro::SemVaga => Self::TenteDepois,
        }
    }
}
