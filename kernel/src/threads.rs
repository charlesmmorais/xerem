//! Threads: várias execuções que se revezam em uma CPU só.
//!
//! Uma thread parada é apenas uma pilha com os registradores guardados no
//! topo. Trocar de thread é guardar os de uma, mudar de pilha e recuperar os
//! da outra. O resto deste arquivo decide para qual ir.

use crate::cpu;
use crate::memoria::{self, Fisico, Virtual, tabelas::Erro};
use crate::processos::Pid;
use crate::segmentos;
use crate::unico::Unico;
use core::arch::global_asm;

const MAXIMO: usize = memoria::PILHAS_DE_THREADS;

/// Prioridades na escala do XNU, que vai de 0 a 127.
pub const OCIOSA: u8 = 0;
pub const NORMAL: u8 = 31;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Evento {
    /// O relógio chegou a este tique.
    Hora(u64),
    /// A thread desta posição terminou.
    Fim(usize),
    /// Um filho deste processo terminou.
    Filho(Pid),
    /// Entrou ou saiu algo deste tubo, ou um dos lados fechou.
    Tubo(usize),
    /// Chegou ou saiu uma mensagem desta porta, ou ela morreu.
    Porta(u8),
    /// Há uma linha digitada.
    Teclado,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Estado {
    /// Rodando ou querendo rodar.
    Pronta,
    Esperando(Evento),
    /// O mesmo, mas desiste quando o relógio chegar a este tique.
    EsperandoAte(Evento, u64),
    /// Acabou, mas a pilha só pode ser devolvida por outra thread.
    Terminada,
}

struct Thread {
    estado: Estado,
    prioridade: u8,
    /// Onde a pilha estava quando ela parou. Só vale enquanto não está rodando.
    pilha: u64,
    /// Onde a pilha começa. É por ali que um programa entra no kernel.
    topo: Virtual,
    /// Tabelas de páginas da tarefa a que pertence.
    raiz: Fisico,
}

struct Escalonador {
    threads: [Option<Thread>; MAXIMO],
    atual: usize,
}

static ESCALONADOR: Unico<Escalonador> =
    Unico::novo(Escalonador { threads: [const { None }; MAXIMO], atual: 0 });

impl Escalonador {
    fn atual(&mut self) -> &mut Thread {
        self.threads[self.atual].as_mut().expect("a thread atual existe")
    }

    /// A thread pronta de maior prioridade. Entre iguais, ganha a que vem
    /// depois da atual, e assim todas têm a sua vez.
    fn escolher(&self) -> usize {
        let mut melhor: Option<(u8, usize)> = None;
        for passo in 1..=MAXIMO {
            let posicao = (self.atual + passo) % MAXIMO;
            if let Some(thread) = &self.threads[posicao]
                && thread.estado == Estado::Pronta
                && melhor.is_none_or(|(prioridade, _)| thread.prioridade > prioridade)
            {
                melhor = Some((thread.prioridade, posicao));
            }
        }
        melhor.expect("a thread ociosa está sempre pronta").1
    }
}

// trocar_pilhas(onde guardar a atual, pilha da próxima)
//
// Só guardamos os registradores que uma função deve preservar. Os outros, quem
// chamou já dá por perdidos. O `ret` volta para onde a *próxima* thread parou.
global_asm!(
    ".globl trocar_pilhas, comeco_de_thread",
    "trocar_pilhas:",
    "push rbx; push rbp; push r12; push r13; push r14; push r15",
    "mov [rdi], rsp",
    "mov rsp, rsi",
    "pop r15; pop r14; pop r13; pop r12; pop rbp; pop rbx",
    "ret",
    // Uma thread nova nunca parou em lugar nenhum. `criar` finge que ela parou
    // aqui, com a função em r12 e o argumento em r13.
    "comeco_de_thread:",
    "sti",
    "mov rdi, r13",
    "call r12",
    "call {terminar}",
    terminar = sym terminar,
);

unsafe extern "C" {
    fn trocar_pilhas(guardar_em: *mut u64, proxima: u64);
    fn comeco_de_thread();
}

/// Transforma a execução atual na primeira thread e cria a ociosa.
pub fn iniciar() {
    let raiz = memoria::raiz_do_kernel();
    ESCALONADOR.usar(|e| {
        e.threads[0] = Some(Thread {
            estado: Estado::Pronta,
            prioridade: NORMAL,
            pilha: 0,
            topo: memoria::PILHA_TOPO,
            raiz,
        });
    });
    // Nunca termina, então ninguém a espera.
    _ = criar(raiz, OCIOSA, ociosa, 0).expect("há memória de sobra no começo");
}

/// Roda quando ninguém mais quer: dorme até a próxima interrupção.
extern "C" fn ociosa(_: u64) {
    loop {
        cpu::dormir_ate_interrupcao();
    }
}

/// Uma thread que ainda precisa ser esperada, com `esperar_fim`.
#[must_use]
pub struct Aguardada(usize);

/// Cria uma thread, que roda `funcao(argumento)` quando for escolhida.
pub fn criar(
    raiz: Fisico,
    prioridade: u8,
    funcao: extern "C" fn(u64),
    argumento: u64,
) -> Result<Aguardada, Erro> {
    ESCALONADOR.usar(|e| {
        let vaga = e.threads.iter().position(Option::is_none).ok_or(Erro::SemMemoria)?;
        let topo = memoria::alocar_pilha(vaga)?;

        // O que `trocar_pilhas` vai tirar da pilha, na ordem.
        let (r15, r14, r13, r12) = (0, 0, argumento, funcao as usize as u64);
        let (rbp, rbx, retorno) = (0, 0, comeco_de_thread as *const () as u64);
        let guardados: [u64; 7] = [r15, r14, r13, r12, rbp, rbx, retorno];
        let pilha = topo.0 - size_of_val(&guardados) as u64;
        // SAFETY: a pilha acabou de ser mapeada e ninguém a usa ainda.
        unsafe { (pilha as *mut [u64; 7]).write(guardados) };

        e.threads[vaga] = Some(Thread { estado: Estado::Pronta, prioridade, pilha, topo, raiz });
        Ok(Aguardada(vaga))
    })
}

/// Passa a CPU para a thread que mais a merece, se não for a atual.
///
/// Volta quando a thread que chamou for escolhida de novo.
pub fn escalonar() {
    cpu::sem_interrupcoes(|| {
        let troca = ESCALONADOR.usar(|e| {
            let proxima = e.escolher();
            if proxima == e.atual {
                return None;
            }
            let guardar_em = &raw mut e.atual().pilha;
            e.atual = proxima;
            segmentos::entrar_por(e.atual().topo);
            Some((guardar_em, e.atual().pilha, e.atual().raiz))
        });
        if let Some((guardar_em, pilha, raiz)) = troca {
            // SAFETY: as duas pilhas ficam na parte do kernel, igual em todos
            // os mapas. Sem interrupções, ninguém mexe no escalonador até aqui.
            unsafe {
                cpu::trocar_mapa(raiz.0);
                trocar_pilhas(guardar_em, pilha);
            }
        }
    });
}

/// Para a thread atual até que `pronto` seja verdade. Ela só confere de novo
/// quando alguém anuncia o evento com `acordar`.
pub fn esperar(evento: Evento, pronto: impl FnMut() -> bool) {
    esperar_ate(evento, None, pronto);
}

/// Como `esperar`, mas também volta quando o relógio passa do prazo, esteja
/// pronto ou não. Com um prazo que já passou, confere uma vez e não para.
pub fn esperar_ate(evento: Evento, prazo: Option<u64>, mut pronto: impl FnMut() -> bool) {
    // Entre conferir e dormir não pode haver interrupção. Se o evento
    // acontecesse nesse intervalo, dormiríamos à espera de algo que já passou.
    cpu::sem_interrupcoes(|| {
        while !pronto() {
            let estado = match prazo {
                None => Estado::Esperando(evento),
                Some(prazo) if crate::relogio::agora() >= prazo => break,
                Some(prazo) => Estado::EsperandoAte(evento, prazo),
            };
            ESCALONADOR.usar(|e| e.atual().estado = estado);
            escalonar();
        }
    });
}

/// Anuncia um evento: quem esperava por ele volta a disputar a CPU.
pub fn acordar(evento: Evento) {
    ESCALONADOR.usar(|e| {
        for thread in e.threads.iter_mut().flatten() {
            let e_este = match thread.estado {
                Estado::Esperando(esperado) => esperado == evento,
                Estado::EsperandoAte(esperado, prazo) => {
                    esperado == evento || Evento::Hora(prazo) == evento
                }
                Estado::Pronta | Estado::Terminada => false,
            };
            if e_este {
                thread.estado = Estado::Pronta;
            }
        }
    });
}

/// Dorme por alguns tiques do relógio.
pub fn dormir(tiques: u64) {
    let hora = crate::relogio::agora() + tiques;
    esperar(Evento::Hora(hora), || crate::relogio::agora() >= hora);
}

/// Espera a thread terminar e devolve a pilha dela.
pub fn esperar_fim(Aguardada(posicao): Aguardada) {
    let terminou = || {
        ESCALONADOR
            .usar(|e| e.threads[posicao].as_ref().is_some_and(|t| t.estado == Estado::Terminada))
    };
    esperar(Evento::Fim(posicao), terminou);
    memoria::liberar_pilha(posicao);
    ESCALONADOR.usar(|e| e.threads[posicao] = None);
}

/// Fim da thread atual. Chega aqui também quando a função dela retorna.
pub extern "C" fn terminar() -> ! {
    cpu::sem_interrupcoes(|| {
        let posicao = ESCALONADOR.usar(|e| {
            e.atual().estado = Estado::Terminada;
            e.atual
        });
        acordar(Evento::Fim(posicao));
        escalonar();
        unreachable!("uma thread terminada voltou a rodar");
    })
}

/// As tabelas de páginas da thread atual, que identificam a tarefa dela.
pub fn raiz_atual() -> Fisico {
    ESCALONADOR.usar(|e| e.atual().raiz)
}

/// Passa a thread atual para outra tarefa.
pub fn mudar_de_tarefa(raiz: Fisico) {
    ESCALONADOR.usar(|e| {
        e.atual().raiz = raiz;
        // SAFETY: a parte do kernel é igual em todos os mapas.
        unsafe { cpu::trocar_mapa(raiz.0) };
    });
}

/// Há alguma thread que usa estas tabelas de páginas?
pub fn alguma_usa(raiz: Fisico) -> bool {
    ESCALONADOR.usar(|e| e.threads.iter().flatten().any(|t| t.raiz == raiz))
}
