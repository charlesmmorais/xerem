//! mach_vm_allocate: memória nova com o programa já rodando.
#![no_std]
#![no_main]

use programas::mach::*;
use programas::{Argumentos, Lado, QUALQUER, fork, println, sair, wait4};

programas::principal!(principal);

const PAGINA: u64 = 4096;

fn principal(_: Argumentos) -> u8 {
    let um = vm_allocate(0, 2 * PAGINA + 1, EM_QUALQUER_LUGAR).unwrap();
    let dois = vm_allocate(0, PAGINA, EM_QUALQUER_LUGAR).unwrap();
    println!("alinhados: {}", um.is_multiple_of(PAGINA) && dois.is_multiple_of(PAGINA));
    println!("separados: {}", dois >= um + 3 * PAGINA || dois + PAGINA <= um);

    // SAFETY: o kernel acabou de nos dar estas três páginas.
    let memoria = unsafe { core::slice::from_raw_parts_mut(um as *mut u8, 3 * PAGINA as usize) };
    println!("cheia de zeros: {}", memoria.iter().all(|&b| b == 0));
    memoria.fill(7);

    // Como toda memória, o filho recebe a sua cópia.
    if let Lado::Filho = fork().unwrap() {
        println!("filho: {}", memoria.iter().all(|&b| b == 7));
        memoria.fill(8);
        sair(0);
    }
    wait4(QUALQUER, 0).unwrap();
    println!("pai: {}", memoria.iter().all(|&b| b == 7));

    // SAFETY: não usamos mais a página do meio.
    println!("devolver a do meio: {:?}", unsafe { vm_deallocate(um + PAGINA, PAGINA) });
    let ler = |endereco: u64| {
        if let Lado::Filho = fork().unwrap() {
            // SAFETY: nenhuma. Se não houver memória ali, queremos o erro.
            sair(unsafe { (endereco as *const u8).read_volatile() });
        }
        wait4(QUALQUER, 0).unwrap().1.0
    };
    println!("as três: {:#x} {:#x} {:#x}", ler(um), ler(um + PAGINA), ler(um + 2 * PAGINA));
    if let Lado::Filho = fork().unwrap() {
        // Aqui quem devolve e quem lê é o mesmo processo, e a CPU acabou de usar
        // o endereço. Ela não pode continuar se lembrando dele.
        let ultima = um + 2 * PAGINA;
        // SAFETY: nenhuma, outra vez: queremos o erro.
        unsafe {
            (ultima as *mut u8).write_volatile(1);
            vm_deallocate(ultima, PAGINA);
            sair((ultima as *const u8).read_volatile());
        }
    }
    println!("ler logo depois de devolver: {:#x}", wait4(QUALQUER, 0).unwrap().1.0);
    // SAFETY: a mesma página.
    println!("devolver de novo: {:?}", unsafe { vm_deallocate(um + PAGINA, PAGINA) });

    println!("no lugar exato: {}", vm_allocate(um + PAGINA, PAGINA, 0) == Ok(um + PAGINA));
    println!("em lugar ocupado: {:?}", vm_allocate(um, PAGINA, 0));
    println!("zerada de novo: {}", ler(um + PAGINA) == 0);
    println!("na página zero: {:?}", vm_allocate(0, PAGINA, 0));
    println!("logo abaixo de 4 GiB: {:?}", vm_allocate((1 << 32) - PAGINA, PAGINA, 0));
    println!("na parte do kernel: {:?}", vm_allocate(0xffff_ffff_8000_0000, PAGINA, 0));
    println!("nada: {:?}", vm_allocate(0, 0, EM_QUALQUER_LUGAR));
    println!("mais do que existe: {:?}", vm_allocate(0, 1 << 50, EM_QUALQUER_LUGAR));
    println!("a conta dá a volta: {:?}", vm_allocate(0, u64::MAX - 10, EM_QUALQUER_LUGAR));
    // SAFETY: não usamos mais nada disto.
    unsafe {
        println!("devolver nada: {:?}", vm_deallocate(um, 0));
        println!("devolver tudo: {:?}", vm_deallocate(um, 3 * PAGINA));
        println!("devolver e dar a volta: {:?}", vm_deallocate(um, u64::MAX));
    }
    0
}
