//! Leitura de um executável Mach-O.
//!
//! O arquivo começa com um cabeçalho, seguido de uma lista de *comandos*. Cada
//! um diz uma coisa ao kernel: "ponha este trecho neste endereço", "comece por
//! aqui". Nada no arquivo merece confiança: todo número é conferido antes de
//! ser usado, e um arquivo ruim vira um erro, nunca um pânico.

use crate::memoria::{LIMITE_DO_USUARIO, PAGINA, Virtual, tabelas::Permissao};

#[derive(Debug)]
pub enum Erro {
    NaoEMachO,
    /// É Mach-O, mas de outra CPU ou não é um programa.
    NaoEProgramaX86,
    /// Um número do arquivo aponta para fora dele ou não faz sentido.
    Malformado,
    /// Usa bibliotecas, e quem as carrega é o dyld (grão 9).
    PrecisaDoDyld,
    SemPontoDeEntrada,
    EscreveEExecuta,
}

/// Um trecho do arquivo e onde ele deve ficar na memória.
pub struct Segmento<'a> {
    pub endereco: Virtual,
    pub tamanho: u64,
    pub conteudo: &'a [u8],
    pub permissao: Permissao,
}

const TAMANHO_DO_CABECALHO: usize = 32;

/// Lê o arquivo, entrega cada segmento a `ao_achar` e devolve o endereço da
/// primeira instrução.
pub fn ler<'a, E: From<Erro>>(
    arquivo: &'a [u8],
    mut ao_achar: impl FnMut(Segmento<'a>) -> Result<(), E>,
) -> Result<Virtual, E> {
    const MAGICO_64: u32 = 0xfeed_facf;
    const X86_64: u32 = 0x0100_0007;
    const EXECUTAVEL: u32 = 2;

    if palavra(arquivo, 0).map_err(|_| Erro::NaoEMachO)? != MAGICO_64 {
        return Err(Erro::NaoEMachO.into());
    }
    if palavra(arquivo, 4)? != X86_64 || palavra(arquivo, 12)? != EXECUTAVEL {
        return Err(Erro::NaoEProgramaX86.into());
    }
    let quantos = palavra(arquivo, 16)?;
    let tamanho = palavra(arquivo, 20)? as usize;
    let mut comandos = trecho(arquivo, TAMANHO_DO_CABECALHO, tamanho)?;

    let mut entrada = None;
    for _ in 0..quantos {
        const LC_UNIXTHREAD: u32 = 0x05;
        const LC_LOAD_DYLINKER: u32 = 0x0e;
        const LC_SEGMENT_64: u32 = 0x19;
        const LC_MAIN: u32 = 0x8000_0028;

        // Todo comando começa com o tipo e o próprio tamanho.
        let tamanho = palavra(comandos, 4)? as usize;
        let comando = trecho(comandos, 0, tamanho)?;
        match palavra(comando, 0)? {
            LC_SEGMENT_64 => {
                if let Some(achado) = segmento(arquivo, comando)? {
                    ao_achar(achado)?;
                }
            }
            LC_UNIXTHREAD => entrada = Some(ponto_de_entrada(comando)?),
            LC_MAIN | LC_LOAD_DYLINKER => return Err(Erro::PrecisaDoDyld.into()),
            _ => {} // informações que não mudam como o programa roda
        }
        if tamanho < 8 {
            return Err(Erro::Malformado.into()); // não sairíamos do lugar
        }
        comandos = &comandos[tamanho..];
    }
    Ok(entrada.ok_or(Erro::SemPontoDeEntrada)?)
}

/// `None` se o segmento só reserva endereços, como o `__PAGEZERO`. Não mapear
/// nada ali já faz qualquer acesso falhar.
fn segmento<'a>(arquivo: &'a [u8], comando: &[u8]) -> Result<Option<Segmento<'a>>, Erro> {
    const LER: u32 = 1;
    const ESCREVER: u32 = 2;
    const EXECUTAR: u32 = 4;

    let endereco = numero(comando, 24)?;
    let tamanho = numero(comando, 32)?;
    let inicio = numero(comando, 40)?;
    let no_arquivo = numero(comando, 48)?;
    let protecao = palavra(comando, 60)?;

    let permissao = match protecao & (LER | ESCREVER | EXECUTAR) {
        0 => return Ok(None),
        p if p & ESCREVER != 0 && p & EXECUTAR != 0 => return Err(Erro::EscreveEExecuta),
        p if p & ESCREVER != 0 => Permissao::Dados,
        p if p & EXECUTAR != 0 => Permissao::Codigo,
        _ => Permissao::Leitura,
    };

    let fim = endereco.checked_add(tamanho).ok_or(Erro::Malformado)?;
    if endereco % PAGINA != 0 || fim > LIMITE_DO_USUARIO || no_arquivo > tamanho {
        return Err(Erro::Malformado);
    }
    let inicio = usize::try_from(inicio).map_err(|_| Erro::Malformado)?;
    let conteudo = trecho(arquivo, inicio, no_arquivo as usize)?;
    Ok(Some(Segmento { endereco: Virtual(endereco), tamanho, conteudo, permissao }))
}

/// O comando traz o valor inicial de todos os registradores. Aceitamos só o
/// caso comum: tudo zero, menos `rip`. Com `rsp` em zero, a pilha é a padrão.
fn ponto_de_entrada(comando: &[u8]) -> Result<Virtual, Erro> {
    const ESTADO_X86_64: u32 = 4;
    const REGISTRADORES: usize = 21;
    const RIP: usize = 16;

    if palavra(comando, 8)? != ESTADO_X86_64 || palavra(comando, 12)? != 2 * REGISTRADORES as u32 {
        return Err(Erro::Malformado);
    }
    let mut entrada = 0;
    for registrador in 0..REGISTRADORES {
        let valor = numero(comando, 16 + 8 * registrador)?;
        if registrador == RIP {
            entrada = valor;
        } else if valor != 0 {
            return Err(Erro::Malformado);
        }
    }
    // Um endereço de kernel aqui não daria privilégio ao programa, mas a CPU
    // pode recusá-lo já no salto, com a culpa caindo sobre o kernel.
    if entrada >= LIMITE_DO_USUARIO {
        return Err(Erro::Malformado);
    }
    Ok(Virtual(entrada))
}

fn trecho(dados: &[u8], inicio: usize, tamanho: usize) -> Result<&[u8], Erro> {
    let fim = inicio.checked_add(tamanho).ok_or(Erro::Malformado)?;
    dados.get(inicio..fim).ok_or(Erro::Malformado)
}

fn palavra(dados: &[u8], posicao: usize) -> Result<u32, Erro> {
    let bytes = trecho(dados, posicao, 4)?;
    Ok(u32::from_le_bytes(bytes.try_into().unwrap()))
}

fn numero(dados: &[u8], posicao: usize) -> Result<u64, Erro> {
    let bytes = trecho(dados, posicao, 8)?;
    Ok(u64::from_le_bytes(bytes.try_into().unwrap()))
}
