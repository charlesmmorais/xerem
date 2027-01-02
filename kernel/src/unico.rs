//! Dados globais que mudam, com um usuário de cada vez.

use crate::cpu;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, Ordering};

/// Enquanto alguém usa o dado, as interrupções ficam desligadas. Sem elas não
/// há troca de thread, e com uma só CPU isso basta para ninguém atrapalhar.
/// Encontrar o dado ocupado só é possível por erro nosso, e o kernel avisa.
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
        cpu::sem_interrupcoes(|| {
            if self.ocupado.swap(true, Ordering::Acquire) {
                panic!("dado global já estava em uso");
            }
            // SAFETY: acabamos de marcar como ocupado, então a referência é única.
            let resultado = acao(unsafe { &mut *self.valor.get() });
            self.ocupado.store(false, Ordering::Release);
            resultado
        })
    }
}
