//! Um shell mínimo: programas, argumentos e `|`.
#![no_std]
#![no_main]

use core::ffi::c_char;
use programas::{
    Argumentos, Errno, Lado, Ponta, QUALQUER, dup2, execve, fork, pipe, print, println, read, sair,
    wait4,
};

programas::principal!(principal);

const LINHA: usize = 256;
const PALAVRAS: usize = 16;

fn principal(_: Argumentos) -> u8 {
    let mut linha = [0; LINHA];
    loop {
        print!("xerem$ ");
        let Some(tamanho) = ler_linha(&mut linha) else {
            println!();
            return 0;
        };
        let linha = &linha[..tamanho];

        let mut palavras = linha.split(|&b| b == b' ').filter(|p| !p.is_empty());
        match palavras.next() {
            None => {}
            Some(b"exit") => return palavras.next().map_or(0, numero),
            Some(b"ajuda") => ajuda(),
            Some(_) => {
                if let Err(Errno(erro)) = executar(linha) {
                    println!("sh: erro {erro}");
                }
            }
        }
    }
}

fn ajuda() {
    println!("Programas: echo, cat, sh, ola, argumentos, conta e os outros testes.");
    println!("Ligue a saída de um à entrada de outro com |. Para sair: exit.");
}

/// Lê até o fim da linha, ou `None` se a entrada acabou.
///
/// Um byte de cada vez: se pegássemos mais, os programas que dividem a entrada
/// com o shell perderiam o que vem depois.
fn ler_linha(linha: &mut [u8]) -> Option<usize> {
    let mut tamanho = 0;
    loop {
        let mut byte = [0];
        match read(0, &mut byte) {
            Ok(0) | Err(_) => return None,
            Ok(_) if byte[0] == b'\n' => return Some(tamanho),
            // O que não couber é ignorado.
            Ok(_) if tamanho < linha.len() => {
                linha[tamanho] = byte[0];
                tamanho += 1;
            }
            Ok(_) => {}
        }
    }
}

fn numero(texto: &[u8]) -> u8 {
    core::str::from_utf8(texto).ok().and_then(|t| t.parse().ok()).unwrap_or(255)
}

/// Roda os programas da linha ao mesmo tempo, cada um ligado ao seguinte.
fn executar(linha: &[u8]) -> Result<(), Errno> {
    // Mesmo que não dê para criar todos, os que nasceram precisam ser
    // esperados. Eles terminam, porque as pontas dos tubos já foram fechadas.
    let criados = criar_todos(linha);
    let ultimo = criados.unwrap_or(0);

    let mut fim = None;
    while let Ok((pid, status)) = wait4(QUALQUER, 0) {
        if pid == ultimo {
            fim = Some(status); // quem conta é o último da linha
        }
    }
    criados?;
    if let Some(status) = fim {
        match (status.codigo(), status.sinal()) {
            (Some(codigo), _) if codigo != 0 => println!("[saiu com {codigo}]"),
            (_, Some(sinal)) => println!("[encerrado pelo sinal {sinal}]"),
            _ => {}
        }
    }
    Ok(())
}

/// Cria um processo para cada parte da linha e devolve o número do último.
///
/// Uma `Ponta` se fecha quando deixa de existir. Assim, nenhum caminho de saída
/// deixa um tubo aberto, o que faria alguém esperar para sempre.
fn criar_todos(linha: &[u8]) -> Result<u64, Errno> {
    let mut entrada = None; // o lado de leitura do tubo anterior
    let mut partes = linha.split(|&b| b == b'|').peekable();
    let mut ultimo = 0;
    while let Some(parte) = partes.next() {
        let (proxima, saida) = match partes.peek() {
            Some(_) => pipe().map(|(l, e)| (Some(Ponta(l)), Some(Ponta(e))))?,
            None => (None, None),
        };
        match fork()? {
            Lado::Filho => {
                drop(proxima);
                ligar(entrada, 0);
                ligar(saida, 1);
                trocar_por(parte)
            }
            Lado::Pai(pid) => ultimo = pid,
        }
        entrada = proxima; // fecha a anterior; `saida` se fecha no fim da volta
    }
    Ok(ultimo)
}

/// No filho: faz da ponta de um tubo a entrada ou a saída padrão. Se não der,
/// ele termina aqui: voltar seria ter dois shells lendo o mesmo teclado.
fn ligar(ponta: Option<Ponta>, lugar: u64) {
    if let Some(ponta) = ponta
        && let Err(Errno(erro)) = dup2(ponta.0, lugar)
    {
        println!("sh: erro {erro}");
        sair(126);
    }
}

/// No filho: vira o programa pedido.
fn trocar_por(comando: &[u8]) -> ! {
    const PASTA: &[u8] = b"/xerem/";
    // Todos os textos em sequência, cada um terminado em zero. O espaço já
    // começa zerado. O primeiro é o caminho completo do programa.
    let mut textos = [0u8; PASTA.len() + LINHA + 1];
    let mut posicoes = [None; PALAVRAS];
    let mut usado = 0;
    let palavras = || comando.split(|&b| b == b' ').filter(|p| !p.is_empty());
    for (i, palavra) in palavras().take(PALAVRAS).enumerate() {
        posicoes[i] = Some(usado);
        if i == 0 && !palavra.starts_with(b"/") {
            textos[..PASTA.len()].copy_from_slice(PASTA);
            usado = PASTA.len();
        }
        textos[usado..][..palavra.len()].copy_from_slice(palavra);
        usado += palavra.len() + 1;
    }
    let Some(nome) = palavras().next() else {
        println!("sh: falta um programa ao lado do |");
        sair(2);
    };

    let mut argumentos = [core::ptr::null::<c_char>(); PALAVRAS + 1];
    for (argumento, posicao) in argumentos.iter_mut().zip(posicoes.iter().flatten()) {
        *argumento = textos[*posicao..].as_ptr().cast();
    }
    // SAFETY: a lista termina em nulo, e cada texto em zero.
    let Errno(erro) = unsafe { execve(argumentos[0], argumentos.as_ptr()) };
    println!("sh: {}: erro {erro}", core::str::from_utf8(nome).unwrap_or("?"));
    sair(127)
}
