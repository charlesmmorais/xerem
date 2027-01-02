//! Portas Mach: nomes, direitos e quantas vezes temos cada um.
#![no_std]
#![no_main]

use programas::mach::{direito::*, modo::*, *};
use programas::{Argumentos, println};

programas::principal!(principal);

fn principal(_: Argumentos) -> u8 {
    println!("a minha tarefa tem sempre o mesmo nome: {}", task_self() == task_self());
    println!("criar só um direito de enviar: {:?}", port_allocate(ENVIAR).err());
    println!("em tarefa nenhuma: {:?}", port_allocate_em(0, RECEBER).err());

    let porta = port_allocate(RECEBER).unwrap();
    println!("largar o direito de receber: {:?}", port_deallocate(porta));
    println!("copiar o de enviar, sem ter: {:?}", port_insert_right(porta, porta, COPY_SEND));
    println!("criar um de enviar: {:?}", port_insert_right(porta, porta, MAKE_SEND));
    println!("e outro: {:?}", port_insert_right(porta, porta, MAKE_SEND));
    println!("mais três: {:?}", port_mod_refs(porta, ENVIAR, 3));
    println!("tirar seis de cinco: {:?}", port_mod_refs(porta, ENVIAR, -6));
    println!("tirar quatro: {:?}", port_mod_refs(porta, ENVIAR, -4));
    println!("largar o último: {:?}", port_deallocate(porta));
    println!("largar mais um: {:?}", port_deallocate(porta));
    println!("receber duas vezes: {:?}", port_mod_refs(porta, RECEBER, 1));

    // Um direito só pode ter um nome em cada tarefa.
    let outra = port_allocate(RECEBER).unwrap();
    println!("usar um nome ocupado: {:?}", port_insert_right(outra, porta, MAKE_SEND));
    println!("dar um segundo nome: {:?}", port_insert_right(0x7f03, porta, MAKE_SEND));

    // O direito de responder uma única vez é a exceção: cada um tem o seu nome.
    println!("um direito de uma vez: {:?}", port_insert_right(0x7f03, porta, MAKE_SEND_ONCE));
    println!("largá-lo: {:?}", port_deallocate(0x7f03));
    println!("agora não há mais: {:?}", port_deallocate(0x7f03));

    // Quando quem recebe desiste, os direitos de enviar viram nomes mortos.
    port_insert_right(porta, porta, MAKE_SEND);
    println!("desistir de receber: {:?}", port_mod_refs(porta, RECEBER, -1));
    println!("já não é de enviar: {:?}", port_mod_refs(porta, ENVIAR, -1));
    println!("é um nome morto: {:?}", port_mod_refs(porta, NOME_MORTO, 0));
    println!("largar o nome morto: {:?}", port_deallocate(porta));
    println!("o nome não existe mais: {:?}", port_deallocate(porta));
    println!("nem para perguntar: {:?}", port_mod_refs(porta, NOME_MORTO, 0));

    // O lugar vago é usado de novo, mas com outro nome. O antigo não serve.
    let nova = port_allocate(RECEBER).unwrap();
    println!("nome novo: {}, e o antigo: {:?}", nova != porta, port_mod_refs(porta, RECEBER, 0));

    println!("direito que não existe: {:?}", port_mod_refs(outra, 77, 0));
    println!("modo que não existe: {:?}", port_insert_right(outra, outra, 77));

    println!("aumentar o que não temos: {:?}", port_mod_refs(outra, ENVIAR, 70_000));
    port_insert_right(outra, outra, MAKE_SEND);
    println!("mais do que cabe na conta: {:?}", port_mod_refs(outra, ENVIAR, 70_000));
    // SAFETY: não há memória ali, e o kernel não escreve nada.
    println!("sem lugar para a resposta: {:?}", unsafe { responder_em(0x10) });
    println!("encerrar a outra: {:?}", port_mod_refs(outra, RECEBER, -1));
    0
}
