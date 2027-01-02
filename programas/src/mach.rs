//! As chamadas da classe Mach: portas, mensagens e memória.
//!
//! Elas não usam a flag de carry. Todas devolvem um código, e zero é sucesso.

use core::arch::asm;

/// O nome de uma porta, que só vale dentro da tarefa. Zero é "nenhuma".
pub type Porta = u32;

/// O código que uma chamada Mach devolve.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Codigo(pub u32);

pub const OK: Codigo = Codigo(0);

impl core::fmt::Debug for Codigo {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        write!(f, "{:#x}", self.0)
    }
}

fn chamar(numero: u64, a: [u64; 6], setimo: u64) -> u64 {
    const CLASSE_MACH: u64 = 1 << 24;
    let resposta;
    // SAFETY: o kernel só mexe na memória que os argumentos indicam, e as
    // funções abaixo só passam memória válida. O sétimo argumento vai na pilha,
    // depois do lugar de um endereço de retorno, que o kernel pula.
    unsafe {
        asm!(
            "push {setimo}", "push 0",
            "syscall",
            "add rsp, 16",
            setimo = in(reg) setimo,
            inlateout("rax") CLASSE_MACH | numero => resposta,
            in("rdi") a[0], in("rsi") a[1], inlateout("rdx") a[2] => _,
            in("r10") a[3], in("r8") a[4], in("r9") a[5],
            lateout("rcx") _, lateout("r11") _,
        );
    }
    resposta
}

fn codigo(numero: u64, a: [u64; 6]) -> Codigo {
    Codigo(chamar(numero, a, 0) as u32)
}

/// A porta que representa a própria tarefa. Quem atende é o kernel.
pub fn task_self() -> Porta {
    chamar(28, [0; 6], 0) as Porta
}

/// Uma porta nova, só para receber respostas.
pub fn mach_reply_port() -> Porta {
    chamar(26, [0; 6], 0) as Porta
}

/// Os tipos de direito sobre uma porta.
pub mod direito {
    pub const ENVIAR: u32 = 0;
    pub const RECEBER: u32 = 1;
    /// Receber de várias portas como se fossem uma.
    pub const CONJUNTO: u32 = 3;
    pub const NOME_MORTO: u32 = 4;
}

/// O que fazer com um direito ao passá-lo adiante.
pub mod modo {
    /// Entrega o direito de receber: a porta muda de dono.
    pub const MOVE_RECEIVE: u32 = 16;
    /// Entrega um direito de enviar que temos.
    pub const MOVE_SEND: u32 = 17;
    /// Entrega um direito de enviar uma única vez.
    pub const MOVE_SEND_ONCE: u32 = 18;
    /// Dá uma cópia do direito de enviar.
    pub const COPY_SEND: u32 = 19;
    /// Quem recebe por uma porta pode criar direitos de enviar para ela.
    pub const MAKE_SEND: u32 = 20;
    pub const MAKE_SEND_ONCE: u32 = 21;
}

pub fn port_allocate_em(tarefa: Porta, direito: u32) -> Result<Porta, Codigo> {
    let mut nome = 0;
    match codigo(16, [tarefa as u64, direito as u64, &raw mut nome as u64, 0, 0, 0]) {
        OK => Ok(nome),
        erro => Err(erro),
    }
}

pub fn port_allocate(direito: u32) -> Result<Porta, Codigo> {
    port_allocate_em(task_self(), direito)
}

/// Cria uma porta e pede memória, com um endereço qualquer para as respostas.
///
/// # Safety
/// O kernel escreve 4 e 8 bytes ali, se puder.
pub unsafe fn responder_em(lugar: u64) -> [Codigo; 2] {
    let eu = task_self() as u64;
    let (receber, opcoes) = (direito::RECEBER as u64, EM_QUALQUER_LUGAR as u64);
    [codigo(16, [eu, receber, lugar, 0, 0, 0]), codigo(10, [eu, lugar, 4096, opcoes, 0, 0])]
}

pub fn port_deallocate(porta: Porta) -> Codigo {
    codigo(18, [task_self() as u64, porta as u64, 0, 0, 0, 0])
}

pub fn port_mod_refs(porta: Porta, direito: u32, diferenca: i32) -> Codigo {
    codigo(19, [task_self() as u64, porta as u64, direito as u64, diferenca as u32 as u64, 0, 0])
}

pub fn port_insert_right(nome: Porta, porta: Porta, modo: u32) -> Codigo {
    codigo(21, [task_self() as u64, nome as u64, porta as u64, modo as u64, 0, 0])
}

/// Põe uma porta nossa em um conjunto.
pub fn port_insert_member(porta: Porta, conjunto: Porta) -> Codigo {
    codigo(22, [task_self() as u64, porta as u64, conjunto as u64, 0, 0, 0])
}

pub fn port_extract_member(porta: Porta, conjunto: Porta) -> Codigo {
    codigo(23, [task_self() as u64, porta as u64, conjunto as u64, 0, 0, 0])
}

/// O `id` da mensagem que devolve uma porta.
pub const PORTA_DEVOLVIDA: u32 = 69;

/// Se o direito de receber de `porta` for descartado, o kernel não a mata:
/// manda o direito para `avisar`, dentro de uma mensagem.
pub fn pedir_de_volta(porta: Porta, avisar: Porta) -> Codigo {
    pedir_aviso(porta, PORTA_DEVOLVIDA, avisar, modo::MAKE_SEND_ONCE)
}

pub fn pedir_aviso(porta: Porta, qual: u32, avisar: Porta, modo: u32) -> Codigo {
    let mut anterior: Porta = 0;
    // SAFETY: o lugar é uma variável nossa.
    unsafe { pedir_aviso_em(porta, qual, 0, avisar, modo, &raw mut anterior) }
}

/// # Safety
/// O kernel escreve em `anterior` o pedido que havia antes, se puder.
pub unsafe fn pedir_aviso_em(
    porta: Porta,
    qual: u32,
    contagem: u32,
    avisar: Porta,
    modo: u32,
    anterior: *mut Porta,
) -> Codigo {
    let [porta, qual, contagem, avisar, modo] =
        [porta, qual, contagem, avisar, modo].map(|n| n as u64);
    let a = [task_self() as u64, porta, qual, contagem, avisar, modo];
    Codigo(chamar(77, a, anterior as u64) as u32)
}

pub const EM_QUALQUER_LUGAR: u32 = 1;

/// Pede memória cheia de zeros. Devolve o endereço.
pub fn vm_allocate(mut endereco: u64, tamanho: u64, opcoes: u32) -> Result<u64, Codigo> {
    let lugar = &raw mut endereco as u64;
    match codigo(10, [task_self() as u64, lugar, tamanho, opcoes as u64, 0, 0]) {
        OK => Ok(endereco),
        erro => Err(erro),
    }
}

/// # Safety
/// Nada mais pode usar a memória devolvida.
pub unsafe fn vm_deallocate(endereco: u64, tamanho: u64) -> Codigo {
    codigo(12, [task_self() as u64, endereco, tamanho, 0, 0, 0])
}

/// O começo de toda mensagem.
#[derive(Clone, Copy, Default, Debug)]
#[repr(C)]
pub struct Cabecalho {
    pub bits: u32,
    /// Em bytes, com o cabeçalho. Quem preenche é o kernel, ao entregar.
    pub tamanho: u32,
    /// Ao enviar, o destino. Ao receber, para onde responder.
    pub remota: Porta,
    /// Ao enviar, onde queremos a resposta. Ao receber, por onde chegou.
    pub local: Porta,
    pub voucher: Porta,
    pub id: u32,
}

/// A mensagem leva portas no corpo, e o kernel precisa traduzi-las.
pub const COMPLEXA: u32 = 1 << 31;

pub const fn bits(remota: u32, local: u32) -> u32 {
    remota | local << 8
}

/// Uma porta que viaja dentro de uma mensagem.
#[derive(Clone, Copy, Default, Debug)]
#[repr(C)]
pub struct PortaNoCorpo {
    pub nome: Porta,
    reservado: u32,
    /// 16 bits vagos, o modo e o tipo de descritor, que é zero.
    modo: u32,
}

impl PortaNoCorpo {
    pub const fn nova(nome: Porta, modo: u32) -> Self {
        Self { nome, reservado: 0, modo: modo << 16 }
    }

    pub fn modo(self) -> u32 {
        self.modo >> 16 & 0xff
    }
}

pub mod opcao {
    pub const ENVIAR: u32 = 1;
    pub const RECEBER: u32 = 2;
    /// Se a mensagem não couber, deixa-a na fila e diz o tamanho.
    pub const SE_NAO_COUBER_DEIXAR: u32 = 4;
    /// Com a anterior, diz também de que porta ela é.
    pub const E_DIZER_DE_QUEM: u32 = 8;
    pub const PRAZO_PARA_ENVIAR: u32 = 0x10;
    pub const PRAZO_PARA_RECEBER: u32 = 0x100;
}

/// O que o kernel acrescenta no fim de toda mensagem entregue.
pub const RABICHO: u32 = 8;

/// Envia, recebe ou faz as duas coisas, nessa ordem.
///
/// # Safety
/// `mensagem` precisa ter `a_enviar` bytes para ler e `cabem` para escrever.
pub unsafe fn mach_msg(
    mensagem: *mut Cabecalho,
    opcoes: u32,
    a_enviar: u32,
    cabem: u32,
    receber_de: Porta,
    prazo_ms: u32,
) -> Codigo {
    let a = [mensagem as u64, opcoes as u64, a_enviar as u64, cabem as u64, receber_de as u64];
    codigo(31, [a[0], a[1], a[2], a[3], a[4], prazo_ms as u64])
}

/// Envia `mensagem` inteira, menos o lugar do rabicho.
pub fn enviar<T: Mensagem>(mensagem: &mut T) -> Codigo {
    let inicio = (&raw mut *mensagem).cast();
    let tamanho = size_of::<T>() as u32 - RABICHO;
    // SAFETY: o tamanho não passa do tamanho do tipo.
    unsafe { mach_msg(inicio, opcao::ENVIAR, tamanho, 0, 0, 0) }
}

/// Espera uma mensagem.
pub fn receber<T: Mensagem>(porta: Porta, mensagem: &mut T) -> Codigo {
    let inicio = (&raw mut *mensagem).cast();
    // SAFETY: o tamanho é o do tipo.
    unsafe { mach_msg(inicio, opcao::RECEBER, 0, size_of::<T>() as u32, porta, 0) }
}

/// Tipos que podem ser mensagens.
///
/// # Safety
/// O tipo precisa ser `repr(C)`, começar com um `Cabecalho`, terminar com lugar
/// para o rabicho e aceitar quaisquer bytes em todos os campos.
pub unsafe trait Mensagem {}

/// A porta de bootstrap, a única que um processo já tem ao nascer. Serve para
/// encontrar as outras. Estas funções não são chamadas: são mensagens para a
/// porta da tarefa, e quem responde é o kernel.
pub mod bootstrap {
    use super::*;

    const QUAL: u32 = 4; // TASK_BOOTSTRAP_PORT
    const LER: u32 = 3409;
    const TROCAR: u32 = 3410;
    /// Diz como os números estão escritos: aqui, sempre do jeito do x86.
    const FORMATO: [u32; 2] = [0, 1];

    #[repr(C)]
    union Troca {
        leitura: Leitura,
        troca: Escrita,
        resposta: Resposta,
        com_porta: ComPorta,
    }

    #[derive(Clone, Copy)]
    #[repr(C)]
    struct Leitura(Cabecalho, [u32; 2], u32);

    #[derive(Clone, Copy)]
    #[repr(C)]
    struct Escrita(Cabecalho, u32, PortaNoCorpo, [u32; 2], u32);

    #[derive(Clone, Copy)]
    #[repr(C)]
    struct Resposta(Cabecalho, [u32; 2], u32, [u32; 8]);

    #[derive(Clone, Copy)]
    #[repr(C)]
    struct ComPorta(Cabecalho, u32, PortaNoCorpo, [u32; 8]);

    /// Manda o pedido e espera a resposta, cujo `id` é sempre o do pedido mais 100.
    fn conversar(tarefa: Porta, troca: &mut Troca, tamanho: usize) -> Codigo {
        const OUTRA_RESPOSTA: Codigo = Codigo(-301i32 as u32);
        let resposta = mach_reply_port();
        // SAFETY: toda variante começa com o cabeçalho.
        let codigo = unsafe {
            let id = troca.leitura.0.id;
            troca.leitura.0.remota = tarefa;
            troca.leitura.0.local = resposta;
            troca.leitura.0.bits |= bits(modo::COPY_SEND, modo::MAKE_SEND_ONCE);
            let cabem = size_of::<Troca>() as u32;
            let opcoes = opcao::ENVIAR | opcao::RECEBER;
            match mach_msg((&raw mut *troca).cast(), opcoes, tamanho as u32, cabem, resposta, 0) {
                OK if troca.leitura.0.id != id + 100 => OUTRA_RESPOSTA,
                codigo => codigo,
            }
        };
        port_mod_refs(resposta, direito::RECEBER, -1);
        codigo
    }

    pub fn ler() -> Result<Porta, Codigo> {
        ler_de(task_self())
    }

    pub fn ler_de(tarefa: Porta) -> Result<Porta, Codigo> {
        let cabecalho = Cabecalho { id: LER, ..Default::default() };
        let mut troca = Troca { leitura: Leitura(cabecalho, FORMATO, QUAL) };
        match conversar(tarefa, &mut troca, size_of::<Leitura>()) {
            // SAFETY: a resposta é complexa se traz uma porta; senão, um código.
            OK => unsafe {
                if troca.com_porta.0.bits & COMPLEXA != 0 {
                    Ok(troca.com_porta.2.nome)
                } else {
                    Err(Codigo(troca.resposta.2))
                }
            },
            erro => Err(erro),
        }
    }

    /// Os processos que criarmos daqui em diante nascem com esta porta.
    pub fn trocar(porta: Porta, modo: u32) -> Codigo {
        let cabecalho = Cabecalho { id: TROCAR, bits: COMPLEXA, ..Default::default() };
        let porta = PortaNoCorpo::nova(porta, modo);
        let mut troca = Troca { troca: Escrita(cabecalho, 1, porta, FORMATO, QUAL) };
        match conversar(task_self(), &mut troca, size_of::<Escrita>()) {
            // SAFETY: esta resposta traz só um código.
            OK => unsafe { Codigo(troca.resposta.2) },
            erro => erro,
        }
    }
}
