//! Tarefas: o que um grupo de threads tem em comum.
//!
//! No Mach, a tarefa não executa nada. Ela é a dona dos recursos, e quem
//! executa são as threads dentro dela. Por enquanto o único recurso é o espaço
//! de endereços; as portas chegam no grão 6.

use crate::memoria::tabelas::{Erro, Mapa, Permissao};
use crate::memoria::{Fisico, MAPA_DO_KERNEL, Virtual, fisica};
use crate::threads;

pub struct Tarefa {
    mapa: Mapa,
}

impl Tarefa {
    /// Cria uma tarefa com a metade de baixo dos endereços vazia. A de cima é
    /// a do kernel, igual em todas: assim, trocar de tarefa não tira o chão do
    /// kernel que está fazendo a troca.
    pub fn nova() -> Result<Self, Erro> {
        let mapa = MAPA_DO_KERNEL.usar(|kernel| kernel.as_ref().unwrap().com_o_mesmo_kernel())?;
        Ok(Self { mapa })
    }

    /// Dá à tarefa uma página nova, cheia de zeros, em `endereco`.
    pub fn alocar(&mut self, endereco: Virtual) -> Result<(), Erro> {
        let pagina = fisica::alocar().ok_or(Erro::SemMemoria)?;
        self.mapa.mapear(endereco, pagina, Permissao::Dados).inspect_err(|_| {
            // SAFETY: a página não chegou a ser mapeada, então é só nossa.
            unsafe { fisica::liberar(pagina) };
        })
    }

    pub fn raiz(&self) -> Fisico {
        self.mapa.raiz()
    }

    /// Devolve toda a memória da tarefa.
    pub fn terminar(self) {
        assert!(!threads::alguma_usa(self.raiz()), "a tarefa ainda tem threads");
        // SAFETY: sem threads, ninguém mais usa este mapa nem o que há nele.
        unsafe { self.mapa.destruir() };
    }
}
