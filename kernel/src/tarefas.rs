//! Tarefas: o que um grupo de threads tem em comum.
//!
//! No Mach, a tarefa não executa nada. Ela é a dona dos recursos, e quem
//! executa são as threads dentro dela. Por enquanto o único recurso é o espaço
//! de endereços; as portas chegam no grão 6.

use crate::memoria::tabelas::{Erro, Mapa, Permissao};
use crate::memoria::{Fisico, MAPA_DO_KERNEL, PAGINA, Virtual, fisica, paginas};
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

    /// Dá à tarefa memória nova a partir de `endereco`, que começa com uma
    /// cópia de `conteudo` e continua com zeros até completar `tamanho`.
    pub fn alocar(
        &mut self,
        endereco: Virtual,
        tamanho: u64,
        conteudo: &[u8],
        permissao: Permissao,
    ) -> Result<(), Erro> {
        let mut pedacos = conteudo.chunks(PAGINA as usize);
        for base in paginas(endereco.0, endereco.0 + tamanho) {
            let pagina = fisica::alocar().ok_or(Erro::SemMemoria)?;
            if let Some(pedaco) = pedacos.next() {
                // SAFETY: a página é só nossa, e o pedaço cabe nela.
                unsafe {
                    pagina.ponteiro::<u8>().copy_from_nonoverlapping(pedaco.as_ptr(), pedaco.len());
                }
            }
            self.mapa.mapear(Virtual(base), pagina, permissao).inspect_err(|_| {
                // SAFETY: a página não chegou a ser mapeada, então é só nossa.
                unsafe { fisica::liberar(pagina) };
            })?;
        }
        Ok(())
    }

    /// Uma tarefa nova que vê a mesma memória que esta, que é a atual. Dali em
    /// diante, o que uma escrever a outra não vê.
    pub fn duplicar(&self) -> Result<Self, Erro> {
        let mut nova = Self::nova()?;
        if let Err(erro) = nova.mapa.dividir_com(&self.mapa) {
            nova.terminar();
            return Err(erro);
        }
        Ok(nova)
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
