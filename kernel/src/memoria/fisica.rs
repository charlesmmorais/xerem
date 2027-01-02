//! As páginas de RAM: quais estão livres e quantos usam as outras.
//!
//! Guardamos as livres em uma lista encadeada, e cada elo mora dentro da
//! própria página: ela não está sendo usada para nada mesmo. Alocar e liberar
//! são só tirar e pôr na ponta da lista.
//!
//! Uma página pode ter mais de um dono, quando processos dividem memória. Cada
//! uma tem um contador, e só volta para a lista quando o último dono a libera.

use super::{Fisico, PAGINA, paginas};
use crate::limine::{self, Regiao};
use crate::unico::Unico;

struct Livres {
    /// Zero quer dizer "lista vazia". Por isso a página 0 nunca entra nela.
    primeira: Fisico,
    quantidade: u64,
    /// Páginas que fingimos não ter; ver `deixar_so`.
    escondidas: u64,
    /// Onde começa a lista de contadores, um `u16` por página de RAM.
    contadores: Fisico,
}

static LIVRES: Unico<Livres> = Unico::novo(Livres {
    primeira: Fisico(0),
    quantidade: 0,
    escondidas: 0,
    contadores: Fisico(0),
});

impl Livres {
    /// Quantos donos a página tem. Zero: está livre.
    fn donos(&mut self, pagina: Fisico) -> &mut u16 {
        // SAFETY: `iniciar` reservou um contador para cada página que existe, e
        // o `&mut self` garante que só há uma referência por vez.
        unsafe { &mut *self.contadores.ponteiro::<u16>().add((pagina.0 / PAGINA) as usize) }
    }
}

pub fn iniciar() {
    let livres = || limine::regioes().iter().filter(|r| r.tipo == Regiao::LIVRE);

    // Ainda não há como alocar, então os contadores ocupam o começo do primeiro
    // trecho em que couberem.
    let fim_da_ram = livres().map(|r| r.base + r.tamanho).max().expect("não há memória livre");
    let tamanho = (fim_da_ram / PAGINA * size_of::<u16>() as u64).next_multiple_of(PAGINA);
    let trecho = livres().find(|r| r.base != 0 && r.tamanho >= tamanho);
    let contadores = trecho.expect("não há onde pôr os contadores").base;
    let reservado = contadores..contadores + tamanho;
    LIVRES.usar(|l| l.contadores = Fisico(contadores));
    // SAFETY: o trecho está livre, e a partir de agora é dos contadores.
    unsafe { Fisico(contadores).ponteiro::<u8>().write_bytes(0, tamanho as usize) };

    for regiao in livres() {
        for base in paginas(regiao.base, regiao.base + regiao.tamanho) {
            if base != 0 && !reservado.contains(&base) {
                let pagina = Fisico(base);
                LIVRES.usar(|l| *l.donos(pagina) = 1);
                // SAFETY: o Limine diz que a página está livre, e cada uma entra uma vez.
                unsafe { liberar(pagina) };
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
        *livres.donos(pagina) = 1;
        Some(pagina)
    })?;
    // Zerar evita que o novo dono veja o que o anterior deixou.
    // SAFETY: a página saiu da lista, então é só nossa.
    unsafe { pagina.ponteiro::<u8>().write_bytes(0, PAGINA as usize) };
    Some(pagina)
}

/// Acrescenta um dono à página. Cada dono precisa chamar `liberar` uma vez.
pub fn dividir(pagina: Fisico) {
    LIVRES.usar(|livres| *livres.donos(pagina) += 1);
}

pub fn tem_um_so_dono(pagina: Fisico) -> bool {
    LIVRES.usar(|livres| *livres.donos(pagina) == 1)
}

/// Um dono deixa a página. Ela só fica livre quando não sobra nenhum.
///
/// # Safety
/// Quem chama precisa ser um dono, e não pode mais usar a página.
pub unsafe fn liberar(pagina: Fisico) {
    LIVRES.usar(|livres| {
        let donos = livres.donos(pagina);
        assert!(*donos > 0, "página liberada duas vezes");
        *donos -= 1;
        if *donos == 0 {
            // SAFETY: ninguém mais usa a página.
            unsafe { pagina.ponteiro::<u64>().write(livres.primeira.0) };
            livres.primeira = pagina;
            livres.quantidade += 1;
        }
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
