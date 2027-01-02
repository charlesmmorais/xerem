//! O acordo com o bootloader.
//!
//! Tudo passa por marcas que o Limine procura dentro do binário. A de revisão
//! diz qual versão do protocolo falamos. As outras são pedidos: cada uma tem
//! uma identificação fixa e um ponteiro que o Limine preenche com a resposta.

use core::cell::UnsafeCell;
use core::ffi::{CStr, c_char};

const REVISAO: u64 = 3;

/// Memória que o bootloader altera antes de o kernel começar.
#[repr(transparent)]
struct DoBootloader<T>(UnsafeCell<T>);

// SAFETY: só o bootloader escreve aqui, e antes de o kernel começar.
unsafe impl<T> Sync for DoBootloader<T> {}

impl<T: Copy> DoBootloader<T> {
    fn ler(&self) -> T {
        // SAFETY: o endereço é válido e ninguém mais escreve nele.
        // A leitura é volátil porque o valor mudou sem o compilador saber.
        unsafe { self.0.get().read_volatile() }
    }
}

// Garante que a marca fique no binário mesmo que ninguém a leia no kernel.
#[used]
#[unsafe(link_section = ".limine_requests")]
static MARCA: DoBootloader<[u64; 3]> = DoBootloader(UnsafeCell::new([
    0xf9562b2d5c95a6c8,
    0x6a7b384944536bdc,
    REVISAO, // o Limine troca por zero se aceitar
]));

pub fn revisao_aceita() -> bool {
    MARCA.ler()[2] == 0
}

#[derive(Clone, Copy)]
#[repr(C)]
struct Pedido<T: 'static> {
    id: [u64; 4],
    revisao: u64,
    resposta: Option<&'static T>,
}

const fn pedido<T>(a: u64, b: u64) -> DoBootloader<Pedido<T>> {
    DoBootloader(UnsafeCell::new(Pedido {
        id: [0xc7b1dd30df4c8b88, 0x0a82e883a194f07b, a, b],
        revisao: 0,
        resposta: None,
    }))
}

#[derive(Clone, Copy)]
#[repr(C)]
struct JanelaFisica {
    revisao: u64,
    deslocamento: u64,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct MapaDeMemoria {
    revisao: u64,
    quantidade: u64,
    regioes: *const &'static Regiao,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct EnderecoDoKernel {
    revisao: u64,
    fisico: u64,
    virtual_: u64,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct Arquivos {
    revisao: u64,
    quantidade: u64,
    arquivos: *const &'static ArquivoDoLimine,
}

/// O começo do formato do Limine; os campos seguintes não nos interessam.
#[repr(C)]
struct ArquivoDoLimine {
    revisao: u64,
    endereco: *const u8,
    tamanho: u64,
    caminho: *const c_char,
}

/// Um arquivo que o bootloader deixou na memória.
pub struct Arquivo {
    pub nome: &'static str,
    pub conteudo: &'static [u8],
}

/// Um trecho da memória física e para que ele serve.
#[repr(C)]
pub struct Regiao {
    pub base: u64,
    pub tamanho: u64,
    pub tipo: u64,
}

impl Regiao {
    pub const LIVRE: u64 = 0;
    /// Ainda guarda coisas do Limine, como as respostas que lemos aqui.
    pub const DO_BOOTLOADER: u64 = 5;
}

#[unsafe(link_section = ".limine_requests")]
static JANELA: DoBootloader<Pedido<JanelaFisica>> = pedido(0x48dcf1cb8ad2b852, 0x63984e959a98244b);

#[unsafe(link_section = ".limine_requests")]
static MAPA: DoBootloader<Pedido<MapaDeMemoria>> = pedido(0x67cf3d9d378a806f, 0xe304acdfc50c3c62);

#[unsafe(link_section = ".limine_requests")]
static KERNEL: DoBootloader<Pedido<EnderecoDoKernel>> =
    pedido(0x71ba76863cc55f63, 0xb2644a48c516a487);

/// Distância entre um endereço físico e o virtual por onde o alcançamos.
pub fn deslocamento_fisico() -> u64 {
    let resposta = JANELA.ler().resposta;
    resposta.expect("o Limine não informou a janela física").deslocamento
}

/// O que há na memória física, em ordem de endereço.
pub fn regioes() -> &'static [&'static Regiao] {
    let mapa = MAPA.ler().resposta.expect("o Limine não informou a memória");
    // SAFETY: o protocolo garante `quantidade` ponteiros válidos.
    unsafe { core::slice::from_raw_parts(mapa.regioes, mapa.quantidade as usize) }
}

/// Distância entre o endereço virtual do kernel e onde ele está na memória física.
pub fn deslocamento_do_kernel() -> u64 {
    let kernel = KERNEL.ler().resposta.expect("o Limine não informou onde pôs o kernel");
    kernel.virtual_ - kernel.fisico
}

#[unsafe(link_section = ".limine_requests")]
static ARQUIVOS: DoBootloader<Pedido<Arquivos>> = pedido(0x3e7e279702be32af, 0xca1c4f3bd1280cee);

/// Os arquivos listados como `module_path` no limine.conf. Até o kernel ter um
/// disco, é assim que os programas chegam a ele.
pub fn arquivos() -> impl Iterator<Item = Arquivo> {
    // Sem nenhum arquivo, o Limine pode nem responder.
    let lista = match ARQUIVOS.ler().resposta {
        // SAFETY: o protocolo garante `quantidade` ponteiros válidos.
        Some(r) => unsafe { core::slice::from_raw_parts(r.arquivos, r.quantidade as usize) },
        None => &[],
    };
    lista.iter().map(|a| {
        // SAFETY: o protocolo garante um texto terminado em zero e `tamanho`
        // bytes a partir de `endereco`, que ninguém altera.
        let (caminho, conteudo) = unsafe {
            (CStr::from_ptr(a.caminho), core::slice::from_raw_parts(a.endereco, a.tamanho as usize))
        };
        let caminho = caminho.to_str().expect("nome de arquivo fora do UTF-8");
        Arquivo { nome: caminho.rsplit('/').next().unwrap_or(caminho), conteudo }
    })
}
