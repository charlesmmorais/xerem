//! Xerém: um XNU em grãos.
//!
//! Grão 2: o kernel assume a memória e sobrevive a um acesso inválido.

#![no_std] // Não há sistema operacional por baixo: nós somos o sistema.
#![no_main] // Quem chama a primeira função é o bootloader, não o Rust.

mod cpu;
mod excecoes;
mod limine;
mod memoria;
mod segmentos;
mod serial;
mod unico;

use core::panic::PanicInfo;
use excecoes::{experimentar_escrita, experimentar_leitura};
use memoria::tabelas::Permissao;
use memoria::{MAPA_DO_KERNEL, PAGINA, Virtual, fisica};

/// Primeira função do kernel. O Limine salta para cá.
///
/// Neste ponto a CPU já está em 64 bits, com paginação ligada, uma pilha
/// pronta e as interrupções desligadas. Não há para onde voltar: por isso `!`.
#[unsafe(no_mangle)]
extern "C" fn kmain() -> ! {
    serial::iniciar();

    if !limine::revisao_aceita() {
        panic!("o Limine não aceita a revisão pedida do protocolo de boot");
    }

    println!("Xerém {} (grão 2)", env!("CARGO_PKG_VERSION"));

    // Primeiro as exceções: se a memória der errado, queremos saber por quê.
    segmentos::iniciar();
    excecoes::iniciar();
    memoria::iniciar();

    // SAFETY: `memoria::iniciar` acabou de mapear esta pilha.
    unsafe { cpu::trocar_pilha(memoria::PILHA_TOPO.0, continuar) }
}

/// Daqui em diante, tudo é nosso: código, tabelas de páginas e pilha.
extern "C" fn continuar() -> ! {
    println!("Memória livre: {} MiB", fisica::quantas_livres() * PAGINA / (1024 * 1024));

    if cfg!(feature = "teste-estouro") {
        println!("Estourando a pilha de propósito...");
        estourar_pilha(0);
    }

    conferir_memoria();
    println!("O kernel continua de pé. CPU parada.");
    cpu::encerrar(cpu::Resultado::Sucesso)
}

/// Mapeia uma página, usa, desfaz e confere cada passo.
fn conferir_memoria() {
    let endereco = Virtual(0xffff_ffff_d000_0000); // longe de tudo o que usamos
    let codigo = Virtual(kmain as *const () as u64);
    let antes = fisica::quantas_livres();

    assert_eq!(experimentar_leitura(codigo), Ok(()));
    let recusa = experimentar_escrita(codigo).expect_err("o código deveria ser protegido");
    println!("Escrever no código do kernel: recusado, {recusa}");

    let recusa = experimentar_leitura(endereco).expect_err("não deveria haver página ali");
    println!("Ler {:#x}: recusado, {recusa}", endereco.0);

    let pagina = fisica::alocar().expect("sem memória");
    MAPA_DO_KERNEL.usar(|mapa| {
        let mapa = mapa.as_mut().expect("o mapa do kernel já existe");
        mapa.mapear(endereco, pagina, Permissao::Dados).expect("o endereço estava vago");
    });
    // SAFETY: a página é nossa e acabou de ser mapeada nesse endereço.
    unsafe { (endereco.0 as *mut u64).write_volatile(0xca11ab1e) };
    // SAFETY: a mesma página, agora vista pela janela física.
    let lido = unsafe { pagina.ponteiro::<u64>().read_volatile() };
    assert_eq!(lido, 0xca11ab1e, "os dois endereços deveriam levar à mesma página");
    println!("Ler {:#x} depois de mapear: {lido:#x}", endereco.0);

    let devolvida = MAPA_DO_KERNEL.usar(|mapa| mapa.as_mut()?.desmapear(endereco));
    assert!(devolvida == Some(pagina));
    assert!(experimentar_leitura(endereco).is_err(), "a CPU ainda lembra do mapa antigo");
    // SAFETY: nenhum endereço leva mais a ela, a não ser a janela física.
    unsafe { fisica::liberar(pagina) };

    // Mapear criou tabelas no caminho, que ficam para a próxima vez.
    println!("Páginas gastas em tabelas: {}", antes - fisica::quantas_livres());
}

/// Chama a si mesma até passar do fim da pilha.
#[inline(never)]
#[allow(unconditional_recursion)] // é o objetivo
fn estourar_pilha(profundidade: u64) -> u64 {
    let ocupa_espaco = core::hint::black_box([profundidade; 64]);
    estourar_pilha(profundidade + 1) + ocupa_espaco[0]
}

/// Chamada pelo Rust quando algo dá errado sem conserto.
#[panic_handler]
fn panico(info: &PanicInfo) -> ! {
    println!("PÂNICO: {info}");
    cpu::encerrar(cpu::Resultado::Falha)
}
