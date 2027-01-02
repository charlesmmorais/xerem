//! Tabelas de páginas: como um endereço virtual vira um endereço físico.
//!
//! São quatro níveis de tabelas, cada uma com 512 entradas de 8 bytes, o que
//! dá exatamente uma página. A CPU usa 9 bits do endereço para escolher a
//! entrada em cada nível; os 12 bits que sobram são a posição na página.

use super::{Fisico, LIMITE_DO_USUARIO, PAGINA, Virtual, fisica};
use crate::cpu;

const PRESENTE: u64 = 1 << 0;
const ESCRITA: u64 = 1 << 1;
const USUARIO: u64 = 1 << 2;
/// Não guardar cópias: em um dispositivo, cada leitura e escrita conta.
const SEM_CACHE: u64 = 1 << 4;
/// Este bit a CPU ignora, e é nosso: a página era de escrita, mas está dividida
/// com outro processo. Quem tentar escrever ganha uma cópia só sua.
const COPIAR_AO_ESCREVER: u64 = 1 << 9;
const NAO_EXECUTA: u64 = 1 << 63;
/// Os bits de uma entrada que guardam o endereço da página ou da tabela.
const ENDERECO: u64 = 0x000f_ffff_ffff_f000;

/// Não existe "escrever e executar": quem pudesse gravar um código e rodá-lo
/// seria dono do kernel.
#[derive(Clone, Copy)]
pub enum Permissao {
    Leitura,
    Dados,
    Codigo,
    Dispositivo,
}

impl Permissao {
    fn bits(self) -> u64 {
        match self {
            Self::Leitura => NAO_EXECUTA,
            Self::Dados => ESCRITA | NAO_EXECUTA,
            Self::Codigo => 0,
            Self::Dispositivo => ESCRITA | SEM_CACHE | NAO_EXECUTA,
        }
    }
}

#[derive(Debug)]
pub enum Erro {
    SemMemoria,
    JaMapeado,
}

/// Um espaço de endereços. A raiz é a tabela do nível 4.
pub struct Mapa {
    raiz: Fisico,
}

impl Mapa {
    pub fn novo() -> Result<Self, Erro> {
        Ok(Self { raiz: fisica::alocar().ok_or(Erro::SemMemoria)? })
    }

    /// Faz `virtual_` levar a `fisico`. Os dois são começos de página.
    pub fn mapear(
        &mut self,
        virtual_: Virtual,
        fisico: Fisico,
        permissao: Permissao,
    ) -> Result<(), Erro> {
        let entrada = self.entrada(virtual_, true).ok_or(Erro::SemMemoria)?;
        // SAFETY: `entrada` aponta para dentro de uma tabela nossa.
        unsafe {
            if entrada.read() & PRESENTE != 0 {
                return Err(Erro::JaMapeado);
            }
            entrada.write(fisico.0 | PRESENTE | permissao.bits() | de_quem(virtual_));
        }
        Ok(())
    }

    /// Desfaz `mapear` e devolve a página física, que continua alocada.
    pub fn desmapear(&mut self, virtual_: Virtual) -> Option<Fisico> {
        let fisico = self.traduzir(virtual_)?;
        let entrada = self.entrada(virtual_, false)?;
        // SAFETY: `entrada` aponta para dentro de uma tabela nossa.
        unsafe { entrada.write(0) };
        // A CPU guarda traduções recentes e não percebe a mudança sozinha.
        cpu::esquecer_traducao(virtual_.0);
        Some(fisico)
    }

    /// Página física para a qual `virtual_` leva, se houver.
    pub fn traduzir(&mut self, virtual_: Virtual) -> Option<Fisico> {
        let entrada = self.entrada(virtual_, false)?;
        // SAFETY: `entrada` aponta para dentro de uma tabela nossa.
        let valor = unsafe { entrada.read() };
        (valor & PRESENTE != 0).then_some(Fisico(valor & ENDERECO))
    }

    /// Desce do nível 4 ao 1 e devolve a entrada que decide sobre `virtual_`.
    /// Com `criar`, aloca as tabelas que faltarem no caminho.
    fn entrada(&mut self, virtual_: Virtual, criar: bool) -> Option<*mut u64> {
        let mut tabela = self.raiz;
        for nivel in [4, 3, 2] {
            let entrada = posicao(tabela, virtual_, nivel);
            // SAFETY: `tabela` é uma tabela deste mapa, alcançada pela janela.
            unsafe {
                if entrada.read() & PRESENTE == 0 {
                    if !criar {
                        return None;
                    }
                    // A página vem zerada, ou seja, com 512 entradas ausentes.
                    // Aqui liberamos a escrita; quem restringe é o nível 1.
                    let nova = fisica::alocar()?.0;
                    entrada.write(nova | PRESENTE | ESCRITA | de_quem(virtual_));
                }
                tabela = Fisico(entrada.read() & ENDERECO);
            }
        }
        Some(posicao(tabela, virtual_, 1))
    }

    /// Um mapa novo, vazio na metade de baixo e igual a este na de cima.
    ///
    /// Copiamos só a raiz. As tabelas dos outros níveis ficam em comum, e o que
    /// o kernel mapear depois aparece em todos. A exceção seria uma entrada
    /// nova na raiz, mas todas de que o kernel precisa já existem.
    pub fn com_o_mesmo_kernel(&self) -> Result<Self, Erro> {
        let novo = Self::novo()?;
        for indice in METADE..ENTRADAS {
            // SAFETY: as duas raízes são tabelas de 512 entradas, só nossas.
            unsafe {
                let entrada = self.raiz.ponteiro::<u64>().add(indice).read();
                novo.raiz.ponteiro::<u64>().add(indice).write(entrada);
            }
        }
        Ok(novo)
    }

    /// Passa a dividir com `outro`, que é o mapa em uso, todas as páginas da
    /// metade de baixo. Nenhuma é copiada agora; ver `separar`.
    pub fn dividir_com(&mut self, outro: &Self) -> Result<(), Erro> {
        // SAFETY: as duas raízes são tabelas de nível 4.
        let resultado = unsafe { dividir_entradas(outro.raiz, self.raiz, 4, METADE) };
        // `outro` também perdeu a permissão de escrever, e a CPU não sabe.
        // SAFETY: é o mesmo mapa que já estava em uso.
        unsafe { cpu::trocar_mapa(outro.raiz.0) };
        resultado
    }

    /// Libera as páginas de um trecho da metade de baixo, e pula o que estiver
    /// vago. As tabelas ficam, e servem para a próxima vez.
    pub fn esvaziar(&mut self, inicio: u64, fim: u64) {
        // SAFETY: a raiz é uma tabela de nível 4, e o mapa é nosso.
        unsafe { esvaziar_entradas(self.raiz, 4, inicio, fim.min(LIMITE_DO_USUARIO)) };
    }

    /// Libera as páginas da metade de baixo, as tabelas delas e a raiz.
    ///
    /// # Safety
    /// O mapa não pode estar em uso, nem as páginas dele.
    pub unsafe fn destruir(self) {
        // SAFETY: garantido por quem chama. A metade de cima é do kernel.
        unsafe {
            liberar_entradas(self.raiz, 4, METADE);
            fisica::liberar(self.raiz);
        }
    }

    pub fn raiz(&self) -> Fisico {
        self.raiz
    }
}

const ENTRADAS: usize = 512;
const METADE: usize = ENTRADAS / 2;

/// Faz as primeiras `quantas` entradas de `para`, que está vazia, levarem às
/// mesmas páginas que as de `de`. As tabelas são copiadas; as páginas, não. Se
/// faltar memória, o que já foi feito fica em `para`.
///
/// # Safety
/// As duas precisam ser tabelas daquele nível.
unsafe fn dividir_entradas(
    de: Fisico,
    para: Fisico,
    nivel: u32,
    quantas: usize,
) -> Result<(), Erro> {
    for indice in 0..quantas {
        // SAFETY: as tabelas têm 512 entradas. O resto é garantido por quem chama.
        unsafe {
            let original = de.ponteiro::<u64>().add(indice);
            let copia = para.ponteiro::<u64>().add(indice);
            let mut entrada = original.read();
            if entrada & PRESENTE == 0 {
                continue;
            }
            let destino = Fisico(entrada & ENDERECO);
            if nivel > 1 {
                let tabela = fisica::alocar().ok_or(Erro::SemMemoria)?;
                copia.write(tabela.0 | entrada & !ENDERECO);
                dividir_entradas(destino, tabela, nivel - 1, ENTRADAS)?;
            } else {
                if entrada & ESCRITA != 0 {
                    entrada = entrada & !ESCRITA | COPIAR_AO_ESCREVER;
                    original.write(entrada);
                }
                fisica::dividir(destino);
                copia.write(entrada);
            }
        }
    }
    Ok(())
}

/// Alguém tentou escrever em uma página protegida. Se ela só está assim por ser
/// dividida, dá a este mapa uma cópia própria e devolve `true`. Se a proteção é
/// de verdade, devolve `false`.
pub fn separar(raiz: Fisico, endereco: Virtual) -> Result<bool, Erro> {
    let mut mapa = Mapa { raiz };
    let Some(entrada) = mapa.entrada(endereco, false) else { return Ok(false) };
    // SAFETY: `entrada` aponta para dentro de uma tabela deste mapa.
    let valor = unsafe { entrada.read() };
    if valor & PRESENTE == 0 || valor & COPIAR_AO_ESCREVER == 0 {
        return Ok(false);
    }
    let dividida = Fisico(valor & ENDERECO);
    let bits = valor & !ENDERECO & !COPIAR_AO_ESCREVER | ESCRITA;
    if fisica::tem_um_so_dono(dividida) {
        // Os outros já têm as suas cópias ou terminaram. Não há o que copiar.
        // SAFETY: a mesma entrada de antes.
        unsafe { entrada.write(dividida.0 | bits) };
    } else {
        let nova = fisica::alocar().ok_or(Erro::SemMemoria)?;
        // SAFETY: as duas páginas existem, e este mapa era um dos donos da velha.
        unsafe {
            dividida.ponteiro::<u8>().copy_to_nonoverlapping(nova.ponteiro(), PAGINA as usize);
            entrada.write(nova.0 | bits);
            fisica::liberar(dividida);
        }
    }
    cpu::esquecer_traducao(endereco.0);
    Ok(true)
}

/// Libera tudo o que as primeiras `quantas` entradas de `tabela` alcançam.
///
/// # Safety
/// Nada disso pode estar em uso.
unsafe fn liberar_entradas(tabela: Fisico, nivel: u32, quantas: usize) {
    for indice in 0..quantas {
        // SAFETY: `tabela` tem 512 entradas. O resto é garantido por quem chama.
        unsafe {
            let entrada = tabela.ponteiro::<u64>().add(indice).read();
            if entrada & PRESENTE != 0 {
                let destino = Fisico(entrada & ENDERECO);
                if nivel > 1 {
                    liberar_entradas(destino, nivel - 1, ENTRADAS);
                }
                fisica::liberar(destino);
            }
        }
    }
}

/// Libera as páginas entre `inicio` e `fim` que `tabela` alcança.
///
/// # Safety
/// `tabela` precisa ser daquele nível, e as páginas, de quem chama.
unsafe fn esvaziar_entradas(tabela: Fisico, nivel: u32, inicio: u64, fim: u64) {
    let alcance = PAGINA << (9 * (nivel - 1)); // de cada entrada
    let mut base = inicio;
    while base < fim {
        let proxima = (base / alcance + 1) * alcance;
        let entrada = posicao(tabela, Virtual(base), nivel);
        // SAFETY: `entrada` aponta para dentro da tabela. O resto é garantido
        // por quem chama.
        unsafe {
            let valor = entrada.read();
            let destino = Fisico(valor & ENDERECO);
            if valor & PRESENTE != 0 && nivel > 1 {
                esvaziar_entradas(destino, nivel - 1, base, fim.min(proxima));
            } else if valor & PRESENTE != 0 {
                entrada.write(0);
                cpu::esquecer_traducao(base);
                fisica::liberar(destino);
            }
        }
        base = proxima;
    }
}

/// A metade de baixo é dos programas. A de cima, só o kernel acessa.
fn de_quem(virtual_: Virtual) -> u64 {
    if virtual_.0 < LIMITE_DO_USUARIO { USUARIO } else { 0 }
}

/// Endereço da entrada de `tabela` que `virtual_` escolhe naquele nível.
fn posicao(tabela: Fisico, virtual_: Virtual, nivel: u32) -> *mut u64 {
    let indice = (virtual_.0 >> (12 + 9 * (nivel - 1))) & 0x1ff;
    Fisico(tabela.0 + indice * 8).ponteiro()
}
