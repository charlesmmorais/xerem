//! O acordo com o bootloader.
//!
//! O Limine procura esta marca dentro do binário. Os dois primeiros números
//! são fixos e o identificam; o terceiro é a revisão do protocolo que pedimos.
//! Se ele aceita, troca o terceiro por zero antes de saltar para `kmain`.

use core::cell::UnsafeCell;

const REVISAO: u64 = 3;

#[repr(transparent)]
struct Marca(UnsafeCell<[u64; 3]>);

// SAFETY: só o bootloader escreve na marca, e antes de o kernel começar.
unsafe impl Sync for Marca {}

// Garante que a marca fique no binário mesmo que ninguém a leia no kernel.
#[used]
#[unsafe(link_section = ".limine_requests")]
static MARCA: Marca = Marca(UnsafeCell::new([
    0xf9562b2d5c95a6c8,
    0x6a7b384944536bdc,
    REVISAO,
]));

pub fn revisao_aceita() -> bool {
    // SAFETY: o endereço é válido e ninguém mais escreve nele.
    // A leitura é volátil porque o valor mudou sem o compilador saber.
    let marca = unsafe { MARCA.0.get().read_volatile() };
    marca[2] == 0
}
