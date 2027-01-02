//! Tarefas: o que um grupo de threads tem em comum.
//!
//! No Mach, a tarefa não executa nada. Ela é a dona dos recursos, e quem
//! executa são as threads dentro dela. Os recursos são o espaço de endereços e os
//! direitos sobre portas.

use crate::mach::Portas;
use crate::memoria::tabelas::{self, Mapa, Permissao};
use crate::memoria::{Fisico, LIMITE_DO_USUARIO, MAPA_DO_KERNEL, PAGINA, Virtual, fisica, paginas};
use crate::threads;

pub struct Tarefa {
    mapa: Mapa,
    /// Somem quando a tarefa termina, antes da memória, para que quem conversa
    /// com ela saiba logo.
    portas: Option<Portas>,
    /// Onde procurar lugar para a próxima memória pedida.
    proximo_livre: u64,
}

/// De onde sai a memória pedida com a tarefa já rodando: bem acima do programa
/// e bem abaixo da pilha.
const LIVRES: u64 = 0x1000_0000_0000;

/// Abaixo daqui nunca há memória, para um ponteiro nulo sempre falhar.
const PRIMEIRO_ENDERECO: u64 = 1 << 32;

/// O que pode dar errado quando um programa pede memória.
pub enum Erro {
    /// Não é um endereço que o programa possa usar.
    Endereco,
    /// A conta passa do maior número de 64 bits.
    Tamanho,
    Memoria(tabelas::Erro),
}

impl From<tabelas::Erro> for Erro {
    fn from(erro: tabelas::Erro) -> Self {
        Self::Memoria(erro)
    }
}

impl Tarefa {
    /// Cria uma tarefa com a metade de baixo dos endereços vazia. A de cima é
    /// a do kernel, igual em todas: assim, trocar de tarefa não tira o chão do
    /// kernel que está fazendo a troca.
    pub fn nova() -> Result<Self, tabelas::Erro> {
        let portas = Some(Portas::novas().ok_or(tabelas::Erro::SemMemoria)?);
        let mapa = MAPA_DO_KERNEL.usar(|kernel| kernel.as_ref().unwrap().com_o_mesmo_kernel())?;
        Ok(Self { mapa, portas, proximo_livre: LIVRES })
    }

    /// Dá à tarefa memória nova a partir de `endereco`, que começa com uma
    /// cópia de `conteudo` e continua com zeros até completar `tamanho`.
    pub fn alocar(
        &mut self,
        endereco: Virtual,
        tamanho: u64,
        conteudo: &[u8],
        permissao: Permissao,
    ) -> Result<(), tabelas::Erro> {
        let mut pedacos = conteudo.chunks(PAGINA as usize);
        for base in paginas(endereco.0, endereco.0 + tamanho) {
            let pagina = fisica::alocar().ok_or(tabelas::Erro::SemMemoria)?;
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
    pub fn duplicar(&self) -> Result<Self, tabelas::Erro> {
        let mut nova = Self::nova()?;
        nova.herdar(self);
        if let Err(erro) = nova.mapa.dividir_com(&self.mapa) {
            nova.terminar();
            return Err(erro);
        }
        Ok(nova)
    }

    /// Dá memória cheia de zeros a um programa que já roda, em `pedido` ou onde
    /// houver lugar. Devolve o endereço.
    ///
    /// O XNU só promete a memória, e a entrega quando o programa a toca. Aqui a
    /// entrega é na hora, e quem pede mais do que existe fica sabendo logo.
    pub fn pedir_memoria(&mut self, pedido: Option<u64>, tamanho: u64) -> Result<u64, Erro> {
        if tamanho == 0 {
            return Ok(0);
        }
        let inicio = pedido.unwrap_or(self.proximo_livre);
        let fim = fim_do_trecho(inicio, tamanho)?;
        let mut trecho = (inicio / PAGINA * PAGINA, fim);
        if pedido.is_some() && (trecho.0 < PRIMEIRO_ENDERECO || trecho.1 > LIMITE_DO_USUARIO) {
            return Err(Erro::Endereco);
        }
        if (trecho.1 - trecho.0) / PAGINA > fisica::quantas_livres() {
            return Err(tabelas::Erro::SemMemoria.into());
        }
        while let Some(ocupada) = self.ultima_ocupada(trecho) {
            if pedido.is_some() {
                return Err(tabelas::Erro::JaMapeado.into());
            }
            // O programa escolheu um endereço daqui, ou o pai dele já tinha
            // memória aqui. Tentamos logo depois.
            let inicio = ocupada + PAGINA;
            trecho = (inicio, inicio + (trecho.1 - trecho.0));
        }
        let (inicio, fim) = trecho;
        if fim > LIMITE_DO_USUARIO {
            return Err(tabelas::Erro::SemMemoria.into());
        }
        if let Err(erro) = self.alocar(Virtual(inicio), fim - inicio, &[], Permissao::Dados) {
            // Uma parte pode ter dado certo, e antes tudo ali era vago.
            self.mapa.esvaziar(inicio, fim);
            return Err(erro.into());
        }
        if pedido.is_none() {
            self.proximo_livre = fim;
        }
        Ok(inicio)
    }

    fn ultima_ocupada(&mut self, (inicio, fim): (u64, u64)) -> Option<u64> {
        paginas(inicio, fim).filter(|&p| self.mapa.traduzir(Virtual(p)).is_some()).last()
    }

    /// Tira memória de um programa. O que já estava vago continua assim.
    pub fn devolver_memoria(&mut self, endereco: u64, tamanho: u64) -> Result<(), Erro> {
        let fim = fim_do_trecho(endereco, tamanho)?;
        if tamanho > 0 {
            self.mapa.esvaziar(endereco / PAGINA * PAGINA, fim);
        }
        Ok(())
    }

    pub fn portas(&mut self) -> &mut Portas {
        self.portas.as_mut().expect("a tarefa não terminou")
    }

    /// Encerra as portas da tarefa. Quem chama descarta o que recebe.
    #[must_use]
    pub fn fechar_portas(&mut self) -> Option<Portas> {
        self.portas.take()
    }

    /// Herda da outra o que um programa deixa para o seguinte.
    pub fn herdar(&mut self, outra: &Self) {
        if let (Some(minhas), Some(dela)) = (&mut self.portas, &outra.portas) {
            minhas.herdar(dela);
        }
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

/// Onde termina um trecho, arredondado para páginas inteiras.
fn fim_do_trecho(inicio: u64, tamanho: u64) -> Result<u64, Erro> {
    let fim = inicio.checked_add(tamanho).ok_or(Erro::Tamanho)?;
    fim.checked_next_multiple_of(PAGINA).ok_or(Erro::Tamanho)
}
