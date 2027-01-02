//! Um valor que mora em uma página só dele.
//!
//! O kernel não tem um alocador de tamanhos variados, e a página inteira é
//! desperdício para quase tudo. Mas é simples, e quando a caixa é descartada a
//! página volta sozinha.

use super::{Fisico, PAGINA, fisica};
use core::marker::PhantomData;
use core::ops::{Deref, DerefMut};

pub struct Caixa<T> {
    pagina: Fisico,
    valor: PhantomData<T>,
}

impl<T> Caixa<T> {
    /// Quantos bytes da página o valor deixa vagos.
    pub const SOBRA: usize = PAGINA as usize - size_of::<T>();

    /// `None` se a memória acabou.
    pub fn nova(valor: T) -> Option<Self> {
        let pagina = fisica::alocar()?;
        // SAFETY: a página é só nossa, e `SOBRA` não compila se `T` não couber.
        unsafe { pagina.ponteiro::<T>().write(valor) };
        Some(Self { pagina, valor: PhantomData })
    }

    /// O valor e os bytes que vêm depois dele, que começam zerados.
    pub fn com_sobra(&mut self) -> (&mut T, &mut [u8]) {
        let inicio = self.pagina.ponteiro::<T>();
        // SAFETY: a página é só nossa, e as duas partes não se sobrepõem.
        unsafe {
            (&mut *inicio, core::slice::from_raw_parts_mut(inicio.add(1).cast(), Self::SOBRA))
        }
    }
}

impl<T> Deref for Caixa<T> {
    type Target = T;
    fn deref(&self) -> &T {
        // SAFETY: a página guarda um `T` desde `nova`, e é só nossa.
        unsafe { &*self.pagina.ponteiro() }
    }
}

impl<T> DerefMut for Caixa<T> {
    fn deref_mut(&mut self) -> &mut T {
        self.com_sobra().0
    }
}

impl<T> Drop for Caixa<T> {
    fn drop(&mut self) {
        // SAFETY: ninguém mais tem como chegar ao valor nem à página.
        unsafe {
            self.pagina.ponteiro::<T>().drop_in_place();
            fisica::liberar(self.pagina);
        }
    }
}
