//! Dados globais que mudam, com um usuário de cada vez.

use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, Ordering};

/// Como há uma só CPU e as interrupções estão desligadas, ninguém deveria
/// encontrar o dado ocupado. Se encontrar, é erro nosso, e o kernel avisa.
/// No grão 3, com várias threads, isto passa a esperar a vez.
pub struct Unico<T> {
    ocupado: AtomicBool,
    valor: UnsafeCell<T>,
}

// SAFETY: `usar` nunca entrega o valor a dois usuários ao mesmo tempo.
unsafe impl<T: Send> Sync for Unico<T> {}

impl<T> Unico<T> {
    pub const fn novo(valor: T) -> Self {
        Self { ocupado: AtomicBool::new(false), valor: UnsafeCell::new(valor) }
    }

    pub fn usar<R>(&self, acao: impl FnOnce(&mut T) -> R) -> R {
        if self.ocupado.swap(true, Ordering::Acquire) {
            panic!("dado global já estava em uso");
        }
        // SAFETY: acabamos de marcar como ocupado, então a referência é única.
        let resultado = acao(unsafe { &mut *self.valor.get() });
        self.ocupado.store(false, Ordering::Release);
        resultado
    }
}
