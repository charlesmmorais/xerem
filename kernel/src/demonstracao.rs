//! O que cada grão acrescentou, posto à prova a cada boot.
//!
//! Se algo aqui falhar, o kernel entra em pânico e os testes acusam.

use crate::arquivos::Descritores;
use crate::excecoes::{experimentar_escrita, experimentar_leitura};
use crate::memoria::tabelas::Permissao;
use crate::memoria::{self, MAPA_DO_KERNEL, PAGINA, Virtual, fisica};
use crate::processos::{self, Fim};
use crate::tarefas::Tarefa;
use crate::{limine, portas, println, relogio, threads};
use core::fmt::{self, Write};
use core::sync::atomic::{AtomicU64, Ordering};

/// Grão 2: mapeia uma página, usa, desfaz e confere cada passo.
pub fn memoria() {
    let endereco = Virtual(0xffff_ffff_d000_0000); // longe de tudo o que usamos
    let codigo = Virtual(crate::kmain as *const () as u64);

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
}

/// Grão 3: threads que se revezam e tarefas que não se enxergam.
pub fn threads() {
    revezamento();
    tarefas_isoladas();

    // Da segunda vez, todas as tabelas do kernel já existem. Se faltar uma
    // página no fim, alguém não devolveu o que pegou.
    let antes = fisica::quantas_livres();
    tarefas_isoladas();
    assert_eq!(fisica::quantas_livres(), antes, "alguma página se perdeu");
    println!("Threads e tarefas encerradas: nenhuma página perdida");
}

const DURACAO: u64 = 30; // tiques

/// Duas threads que só fazem contas e nunca pedem para parar.
fn revezamento() {
    static ULTIMA: AtomicU64 = AtomicU64::new(0);
    static TROCAS: AtomicU64 = AtomicU64::new(0);

    extern "C" fn contar(eu: u64) {
        let fim = relogio::agora() + DURACAO;
        while relogio::agora() < fim {
            // Se a última a passar por aqui foi a outra, houve uma troca.
            if ULTIMA.swap(eu, Ordering::Relaxed) != eu {
                TROCAS.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    let kernel = memoria::raiz_do_kernel();
    let a = threads::criar(kernel, threads::NORMAL, contar, 1).expect("sem memória");
    let b = threads::criar(kernel, threads::NORMAL, contar, 2).expect("sem memória");
    threads::esperar_fim(a);
    threads::esperar_fim(b);

    let trocas = TROCAS.load(Ordering::Relaxed);
    println!("Duas threads em {DURACAO} tiques: {trocas} trocas, nenhuma pedida por elas");
    assert!(trocas >= DURACAO / 2, "o relógio não está interrompendo as threads");
}

/// Duas tarefas usam o mesmo endereço, e cada uma só vê o que é seu.
fn tarefas_isoladas() {
    const ENDERECO: Virtual = Virtual(0x40_0000);

    extern "C" fn escrever_e_conferir(valor: u64) {
        let ponteiro = ENDERECO.0 as *mut u64;
        // SAFETY: a tarefa desta thread tem uma página neste endereço.
        unsafe { ponteiro.write_volatile(valor) };
        threads::dormir(2); // tempo de sobra para a outra escrever também
        // SAFETY: a mesma página.
        let lido = unsafe { ponteiro.read_volatile() };
        println!("Tarefa {valor}: escreveu {valor} em {:#x} e leu {lido}", ENDERECO.0);
        assert_eq!(lido, valor, "uma tarefa enxergou a memória da outra");
    }

    let tarefas = [1, 2].map(|valor| {
        let mut tarefa = Tarefa::nova().expect("sem memória");
        tarefa.alocar(ENDERECO, PAGINA, &[], Permissao::Dados).expect("o endereço estava vago");
        let raiz = tarefa.raiz();
        let thread = threads::criar(raiz, threads::NORMAL, escrever_e_conferir, valor);
        (tarefa, thread.expect("sem memória"))
    });
    for (tarefa, thread) in tarefas {
        threads::esperar_fim(thread);
        tarefa.terminar();
    }
}

/// Grãos 4 a 7: roda cada programa que veio com o kernel.
///
/// As linhas que começam com `---` são para `programas/conferir.py`, que compara
/// o que há entre elas com a resposta do XNU.
pub fn programas() {
    for limine::Arquivo { nome, .. } in limine::arquivos() {
        let antes = fisica::quantas_livres();
        println!("--- {nome}");
        match rodar(nome, Descritores::sem_entrada()) {
            Ok(fim) => println!("--- {nome}: {fim}"),
            Err(erro) => println!("--- {nome}: não rodou: {erro:?}"),
        }
        assert_eq!(fisica::quantas_livres(), antes, "{nome} deixou memória para trás");
        assert_eq!(portas::quantas_existem(), 0, "{nome} deixou portas para trás");
    }
}

/// Roda um programa com uma página livre, depois duas, e assim por diante, até
/// haver o bastante. Cada rodada falha em um ponto diferente, e em nenhum deles
/// o kernel pode cair ou perder memória.
pub fn escassez() {
    let antes = fisica::quantas_livres();
    let bastam = (1..).find(|&paginas| {
        fisica::deixar_so(Some(paginas));
        let fim = rodar("economico", Descritores::sem_entrada());
        fisica::deixar_so(None);
        assert_eq!(fisica::quantas_livres(), antes, "perdeu memória com {paginas} páginas");
        assert_eq!(portas::quantas_existem(), 0, "perdeu uma porta com {paginas} páginas");
        matches!(fim, Ok(Fim::Saiu(0)))
    });
    println!("Sem memória em {} pontos diferentes: nenhum derrubou o kernel", bastam.unwrap() - 1);
}

/// Vinte cópias de um processo de 3 MiB cabem em 8 MiB, porque a memória só é
/// copiada onde alguém escreve.
pub fn economia() {
    fisica::deixar_so(Some(8 * 1024 * 1024 / PAGINA));
    let fim = rodar("multidao", Descritores::sem_entrada());
    fisica::deixar_so(None);
    assert!(matches!(fim, Ok(Fim::Saiu(0))), "as cópias deveriam caber");
}

/// Um shell de verdade, com quem estiver no teclado. Quem o roda é o iniciador,
/// para que os programas achem os serviços.
pub fn shell() {
    println!("\nDigite ajuda para ver o que dá para fazer.\n");
    match rodar("iniciador", Descritores::com_terminal()) {
        Ok(fim) => println!("Fim do shell: {fim}"),
        Err(erro) => println!("O shell não rodou: {erro:?}"),
    }
}

fn rodar(nome: &str, descritores: Descritores) -> Result<Fim, processos::Erro> {
    let mut caminho = Texto::<128>::novo();
    write!(caminho, "/xerem/{nome}").expect("nome comprido demais");
    processos::executar(caminho.como_str(), descritores)
}

/// Um texto de tamanho limitado, já que o kernel não tem onde alocar um maior.
struct Texto<const MAXIMO: usize> {
    bytes: [u8; MAXIMO],
    usados: usize,
}

impl<const MAXIMO: usize> Texto<MAXIMO> {
    fn novo() -> Self {
        Self { bytes: [0; MAXIMO], usados: 0 }
    }

    fn como_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.usados]).expect("só recebe textos inteiros")
    }
}

impl<const MAXIMO: usize> Write for Texto<MAXIMO> {
    fn write_str(&mut self, texto: &str) -> fmt::Result {
        let fim = self.usados + texto.len();
        let lugar = self.bytes.get_mut(self.usados..fim).ok_or(fmt::Error)?;
        lugar.copy_from_slice(texto.as_bytes());
        self.usados = fim;
        Ok(())
    }
}
