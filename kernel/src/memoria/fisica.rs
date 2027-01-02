//! As páginas livres de RAM.
//!
//! Guardamos uma lista encadeada, e cada elo mora dentro da própria página
//! livre: ela não está sendo usada para nada mesmo. Alocar e liberar são só
//! tirar e pôr na ponta da lista.

use super::{Fisico, PAGINA, paginas};
use crate::limine::{self, Regiao};
use crate::unico::Unico;

struct Livres {
    /// Zero quer dizer "lista vazia". Por isso a página 0 nunca entra nela.
    primeira: Fisico,
    quantidade: u64,
    /// Páginas que fingimos não ter; ver `deixar_so`.
    escondidas: u64,
}

static LIVRES: Unico<Livres> =
    Unico::novo(Livres { primeira: Fisico(0), quantidade: 0, escondidas: 0 });

pub fn iniciar() {
    for regiao in limine::regioes().iter().filter(|r| r.tipo == Regiao::LIVRE) {
        for base in paginas(regiao.base, regiao.base + regiao.tamanho) {
            if base != 0 {
                // SAFETY: o Limine diz que a página está livre, e cada uma entra uma vez.
                unsafe { liberar(Fisico(base)) };
            }
        }
    }
}

/// Entrega uma página cheia de zeros, ou `None` se a RAM acabou.
pub fn alocar() -> Option<Fisico> {
    let pagina = LIVRES.usar(|livres| {
        let pagina = livres.primeira;
        if pagina == Fisico(0) || livres.quantidade <= livres.escondidas {
            return None;
        }
        // SAFETY: toda página da lista está livre e guarda o endereço da próxima.
        livres.primeira = Fisico(unsafe { pagina.ponteiro::<u64>().read() });
        livres.quantidade -= 1;
        Some(pagina)
    })?;
    // Zerar evita que o novo dono veja o que o anterior deixou.
    // SAFETY: a página saiu da lista, então é só nossa.
    unsafe { pagina.ponteiro::<u8>().write_bytes(0, PAGINA as usize) };
    Some(pagina)
}

/// Devolve uma página.
///
/// # Safety
/// Ninguém pode continuar usando a página, e ela não pode já estar livre.
pub unsafe fn liberar(pagina: Fisico) {
    LIVRES.usar(|livres| {
        // SAFETY: garantido por quem chama.
        unsafe { pagina.ponteiro::<u64>().write(livres.primeira.0) };
        livres.primeira = pagina;
        livres.quantidade += 1;
    });
}

pub fn quantas_livres() -> u64 {
    LIVRES.usar(|livres| livres.quantidade)
}

/// Para testes: age como se só restassem `quantas` páginas. `None` desfaz.
pub fn deixar_so(quantas: Option<u64>) {
    LIVRES.usar(|livres| {
        livres.escondidas = quantas.map_or(0, |q| livres.quantidade.saturating_sub(q));
    });
}
