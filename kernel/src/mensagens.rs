//! `mach_msg`: leva mensagens entre tarefas.
//!
//! O caminho é sempre o mesmo. Na ida, cada nome que o programa escreveu vira o
//! direito que ele tem. Na volta, cada direito vira um nome de quem recebe. Os
//! bytes do meio são copiados sem que o kernel olhe para eles.

use crate::excecoes::{copiar_do_usuario, copiar_para_o_usuario};
use crate::mach;
use crate::memoria::Virtual;
use crate::memoria::caixa::Caixa;
use crate::nomes::{self, MORTA, Modo, NENHUMA};
use crate::portas::{self, Direito, Entrega, Recepcao, Tipo};
use crate::processos::com_portas;
use crate::relogio;

pub mod opcao {
    pub const ENVIAR: u32 = 1;
    pub const RECEBER: u32 = 2;
    pub const SE_NAO_COUBER_DEIXAR: u32 = 4;
    /// Só tem efeito com a anterior: diz também de que porta é.
    pub const E_DIZER_DE_QUEM: u32 = 8;
    pub const PRAZO_PARA_ENVIAR: u32 = 0x10;
    pub const PRAZO_PARA_RECEBER: u32 = 0x100;
    pub const TODAS: u32 = E_DIZER_DE_QUEM
        | ENVIAR
        | RECEBER
        | SE_NAO_COUBER_DEIXAR
        | PRAZO_PARA_ENVIAR
        | PRAZO_PARA_RECEBER;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum Erro {
    NaoSuportado = 46,
    OrigemRuim = 0x1000_0002,
    DestinoInvalido = 0x1000_0003,
    FilaCheia = 0x1000_0004,
    Pequena = 0x1000_0008,
    RespostaInvalida = 0x1000_0009,
    DireitoInvalido = 0x1000_000a,
    SemMemoria = 0x1000_000d,
    Grande = 0x1000_000e,
    DescritorInvalido = 0x1000_000f,
    CabecalhoInvalido = 0x1000_0010,
    NinguemRecebe = 0x1000_4002,
    NadaChegou = 0x1000_4003,
    NaoCoube = 0x1000_4004,
    DestinoRuim = 0x1000_4008,
    /// O corpo chegou, mas faltou nome para alguma das portas.
    FaltouNome = 0x1000_600c,
}

const COMPLEXA: u32 = 1 << 31;

/// Os seis números do começo de toda mensagem.
#[derive(Clone, Copy, Default)]
struct Cabecalho {
    bits: u32,
    tamanho: u32,
    remota: u32,
    local: u32,
    voucher: u32,
    id: u32,
}

impl Cabecalho {
    fn ler(origem: Virtual) -> Result<Self, Erro> {
        let mut bytes = [0; Mensagem::CABECALHO as usize];
        copiar_do_usuario(origem, &mut bytes).map_err(|_| Erro::OrigemRuim)?;
        let [bits, tamanho, remota, local, voucher, id] =
            core::array::from_fn(|i| numero(&bytes, 4 * i));
        Ok(Self { bits, tamanho, remota, local, voucher, id })
    }

    fn bytes(self) -> [u8; Mensagem::CABECALHO as usize] {
        let Self { bits, tamanho, remota, local, voucher, id } = self;
        let mut bytes = [0; _];
        for (lugar, numero) in bytes.chunks_mut(4).zip([bits, tamanho, remota, local, voucher, id])
        {
            lugar.copy_from_slice(&numero.to_le_bytes());
        }
        bytes
    }

    fn modo_da_remota(self) -> u32 {
        self.bits & 0x1f
    }

    fn modo_da_local(self) -> u32 {
        self.bits >> 8 & 0x1f
    }
}

pub fn numero(bytes: &[u8], posicao: usize) -> u32 {
    u32::from_le_bytes(bytes[posicao..posicao + 4].try_into().unwrap())
}

/// Uma porta dentro do corpo ocupa 12 bytes: o nome, quatro sem uso, dois sem
/// uso, o modo e o tipo de descritor. Antes de todas vem a quantidade.
fn lugar_da_porta(indice: usize) -> usize {
    4 + 12 * indice
}
const MODO: usize = 10;
const TIPO: usize = 11;

const MAXIMO_DE_PORTAS: usize = 32;

/// Uma mensagem a caminho. O corpo vem logo depois, na mesma página.
pub struct Mensagem {
    /// A próxima da fila.
    pub proxima: Option<Caixa<Mensagem>>,
    /// Avisos que chegaram depois desta mensagem e antes da próxima.
    pub avisos_depois: u32,
    /// Em bytes, com o cabeçalho.
    pub tamanho: u32,
    pub id: u32,
    complexa: bool,
    /// Só falta enquanto a mensagem está sendo montada.
    destino: Option<Direito>,
    resposta: Resposta,
    /// Os direitos que vão no corpo.
    pub portas: [Option<Direito>; MAXIMO_DE_PORTAS],
    /// Leva uma porta para dentro dela mesma, e por isso não pode ser entregue.
    pub circular: bool,
}

/// Para onde quem recebe deve responder.
enum Resposta {
    Nenhuma,
    /// Quem enviou escreveu `MORTA` no lugar do nome.
    Morta(Tipo),
    Porta(Direito),
}

/// O número com que o XNU indica cada tipo de direito que chega.
fn codigo(tipo: Tipo) -> u32 {
    match tipo {
        Tipo::Conjunto => unreachable!("conjuntos não viajam"),
        Tipo::Receber => Modo::MoverReceber as u32,
        Tipo::Enviar => Modo::MoverEnviar as u32,
        Tipo::UmaVez => Modo::MoverUmaVez as u32,
    }
}

impl Mensagem {
    /// Tamanho do cabeçalho, e portanto da menor mensagem.
    pub const CABECALHO: u32 = 24;

    const CORPO: usize = Caixa::<Self>::SOBRA;

    fn vazia(tamanho: u32, id: u32, complexa: bool) -> Option<Caixa<Self>> {
        Caixa::nova(Self {
            proxima: None,
            avisos_depois: 0,
            tamanho,
            id,
            complexa,
            destino: None,
            resposta: Resposta::Nenhuma,
            portas: [const { None }; MAXIMO_DE_PORTAS],
            circular: false,
        })
    }

    /// O aviso que leva de volta o direito de receber de uma porta. Quem o
    /// descartar põe o direito nele.
    pub fn de_devolucao(destino: Direito) -> Option<Caixa<Self>> {
        const ID: u32 = 69; // MACH_NOTIFY_PORT_DESTROYED
        let mut aviso = Self::vazia(Self::CABECALHO + lugar_da_porta(1) as u32, ID, true)?;
        aviso.corpo()[0] = 1; // uma porta
        aviso.corpo()[lugar_da_porta(0) + MODO] = Modo::MoverReceber as u8;
        aviso.destino = Some(destino);
        Some(aviso)
    }

    pub fn destino(&self) -> &Direito {
        self.destino.as_ref().expect("a mensagem está pronta")
    }
}

impl Caixa<Mensagem> {
    pub fn corpo(&mut self) -> &mut [u8] {
        let (mensagem, sobra) = self.com_sobra();
        &mut sobra[..(mensagem.tamanho - Mensagem::CABECALHO) as usize]
    }

    /// A porta que veio no corpo, se for só uma.
    pub fn porta_unica(&mut self) -> Option<Option<Direito>> {
        let uma = self.complexa && numero(self.corpo(), 0) == 1;
        uma.then(|| self.portas[0].take())
    }

    /// Responde a esta mensagem em nome do kernel, se alguém pediu resposta. Se
    /// faltar memória, o direito de responder é descartado, e quem espera recebe
    /// o aviso.
    pub fn responder(mut self, id: u32, corpo: &[u8], porta: Option<Option<Direito>>) {
        let Resposta::Porta(destino) = core::mem::replace(&mut self.resposta, Resposta::Nenhuma)
        else {
            return;
        };
        let tamanho = Mensagem::CABECALHO + corpo.len() as u32;
        // O kernel não escreve para si mesmo: poderia não parar nunca.
        if destino.do_kernel() {
            return;
        }
        let Some(mut nova) = Mensagem::vazia(tamanho, id, porta.is_some()) else { return };
        nova.corpo().copy_from_slice(corpo);
        nova.portas[0] = porta.flatten();
        nova.destino = Some(destino);
        // Com prazo zero o kernel nunca espera por um programa. Se a fila
        // estiver cheia, a resposta se perde.
        _ = portas::enviar(nova, Some(0));
    }

    /// Troca os direitos do corpo por nomes da tarefa atual.
    fn dar_nomes(&mut self) -> Result<(), Erro> {
        let mut resultado = Ok(());
        for indice in 0..MAXIMO_DE_PORTAS {
            if let Some(direito) = self.portas[indice].take() {
                let nome = com_portas(|p| p.nomes.guardar(direito)).unwrap_or_else(|_| {
                    resultado = Err(Erro::FaltouNome);
                    NENHUMA
                });
                let inicio = lugar_da_porta(indice);
                self.corpo()[inicio..inicio + 4].copy_from_slice(&nome.to_le_bytes());
            }
        }
        resultado
    }

    fn modo_da_resposta(&self) -> u32 {
        match &self.resposta {
            Resposta::Nenhuma => 0,
            Resposta::Morta(tipo) => codigo(*tipo),
            Resposta::Porta(direito) => codigo(direito.tipo()),
        }
    }

    /// O nome e o modo da porta de resposta, para quem recebe.
    fn nome_da_resposta(&mut self) -> Result<(u32, u32), Erro> {
        let modo = self.modo_da_resposta();
        let nome = match core::mem::replace(&mut self.resposta, Resposta::Nenhuma) {
            Resposta::Nenhuma => NENHUMA,
            Resposta::Morta(_) => MORTA,
            Resposta::Porta(direito) => {
                com_portas(|p| p.nomes.guardar(direito)).map_err(|_| Erro::FaltouNome)?
            }
        };
        Ok((nome, modo))
    }
}

/// A chamada inteira: envia, recebe ou faz as duas coisas, nessa ordem. Se o
/// envio falha, não recebe.
pub fn mach_msg(
    mensagem: Virtual,
    opcoes: u32,
    a_enviar: u32,
    cabem: u32,
    receber_de: u32,
    prazo_ms: u32,
) -> Result<(), Erro> {
    if opcoes & !opcao::TODAS != 0 {
        return Err(Erro::NaoSuportado);
    }
    let prazo = |opcao| (opcoes & opcao != 0).then(|| relogio::daqui_a(prazo_ms));
    if opcoes & opcao::ENVIAR != 0 {
        let pronta = montar(mensagem, a_enviar)?;
        if pronta.destino().do_kernel() {
            mach::atender_mensagem(pronta);
        } else if let Err(volta) = portas::enviar(pronta, prazo(opcao::PRAZO_PARA_ENVIAR)) {
            devolver(volta, mensagem);
            return Err(Erro::FilaCheia);
        }
    }
    if opcoes & opcao::RECEBER != 0 {
        let recepcao = com_portas(|p| p.nomes.recepcao(receber_de));
        let recepcao = recepcao.map_err(|_| Erro::NinguemRecebe)?;
        let deixar = opcoes & opcao::SE_NAO_COUBER_DEIXAR != 0;
        let prazo = prazo(opcao::PRAZO_PARA_RECEBER);
        let dizer = opcoes & opcao::E_DIZER_DE_QUEM != 0;
        receber(recepcao, mensagem, cabem, deixar.then_some(dizer), prazo)?;
    }
    Ok(())
}

/// Copia a mensagem do programa e troca os nomes por direitos.
fn montar(origem: Virtual, tamanho: u32) -> Result<Caixa<Mensagem>, Erro> {
    if tamanho < Mensagem::CABECALHO || !tamanho.is_multiple_of(4) {
        return Err(Erro::Pequena);
    }
    let cabecalho = Cabecalho::ler(origem)?;
    if (tamanho - Mensagem::CABECALHO) as usize > Mensagem::CORPO {
        return Err(Erro::Grande);
    }
    let complexa = cabecalho.bits & COMPLEXA != 0;
    let mut nova = Mensagem::vazia(tamanho, cabecalho.id, complexa).ok_or(Erro::SemMemoria)?;
    let depois = Virtual(origem.0 + Mensagem::CABECALHO as u64);
    copiar_do_usuario(depois, nova.corpo()).map_err(|_| Erro::OrigemRuim)?;
    let quantas = if complexa { contar_portas(nova.corpo())? } else { 0 };

    (nova.destino, nova.resposta) = com_portas(|p| ler_enderecos(&mut p.nomes, cabecalho))?;
    for indice in 0..quantas {
        let descritor = &mut nova.corpo()[lugar_da_porta(indice)..];
        if descritor[TIPO] != 0 {
            return Err(Erro::DescritorInvalido); // memória e listas de portas
        }
        let modo = Modo::do_numero(descritor[MODO] as u32).ok_or(Erro::DireitoInvalido)?;
        descritor[MODO] = codigo(modo.resultado()) as u8;
        let nome = numero(descritor, 0);
        if nome != NENHUMA && nome != MORTA {
            let direito = com_portas(|p| p.nomes.retirar(nome, modo));
            let direito = direito.map_err(|_| Erro::DireitoInvalido)?;
            if let Some(direito) = direito.as_ref().filter(|d| d.tipo() == Tipo::Receber)
                && !direito.viajar(nova.destino())
            {
                nova.circular = true;
            }
            let descritor = &mut nova.corpo()[lugar_da_porta(indice)..];
            if direito.is_none() {
                descritor[..4].copy_from_slice(&MORTA.to_le_bytes());
            }
            nova.portas[indice] = direito;
        }
    }
    Ok(nova)
}

fn contar_portas(corpo: &[u8]) -> Result<usize, Erro> {
    if corpo.len() < 4 {
        return Err(Erro::Pequena);
    }
    let quantas = numero(corpo, 0) as usize;
    if quantas > (corpo.len() - 4) / 12 {
        return Err(Erro::Pequena);
    }
    if quantas > MAXIMO_DE_PORTAS { Err(Erro::Grande) } else { Ok(quantas) }
}

/// No cabeçalho só cabem direitos de enviar.
fn modo_de_enviar(numero: u32) -> Result<Modo, Erro> {
    let modo = Modo::do_numero(numero).filter(|&modo| modo != Modo::MoverReceber);
    modo.ok_or(Erro::CabecalhoInvalido)
}

/// Os direitos do cabeçalho. Só tira algo da tarefa se os dois forem bons.
fn ler_enderecos(
    nomes: &mut nomes::Nomes,
    cabecalho: Cabecalho,
) -> Result<(Option<Direito>, Resposta), Erro> {
    let Cabecalho { remota, local, .. } = cabecalho;
    let modo_da_local = match (cabecalho.modo_da_local(), local) {
        (0, NENHUMA) => None,
        (numero, _) => Some(modo_de_enviar(numero)?),
    };
    let modo = modo_de_enviar(cabecalho.modo_da_remota())?;
    let uma_vez = modo == Modo::MoverUmaVez || modo_da_local == Some(Modo::MoverUmaVez);
    if nomes.conferir(remota, modo) != Ok(true) || remota == local && uma_vez {
        return Err(Erro::DestinoInvalido);
    }
    let com_resposta = modo_da_local.filter(|_| local != NENHUMA && local != MORTA);
    if com_resposta.is_some_and(|modo| nomes.conferir(local, modo) != Ok(true)) {
        return Err(Erro::RespostaInvalida);
    }

    let destino = nomes.retirar(remota, modo).map_err(|_| Erro::DestinoInvalido)?;
    let resposta = match (modo_da_local, com_resposta) {
        (_, Some(modo)) => {
            let direito = nomes.retirar(local, modo).ok().flatten();
            Resposta::Porta(direito.ok_or(Erro::RespostaInvalida)?)
        }
        (Some(modo), None) if local == MORTA => Resposta::Morta(modo.resultado()),
        _ => Resposta::Nenhuma,
    };
    Ok((destino, resposta))
}

/// Espera uma mensagem e a entrega em `lugar`, onde cabem `cabem` bytes. Se não
/// couber, ela se perde, ou fica na fila se houver `deixar`; nesse caso, ele diz
/// se é para contar de que porta ela é.
fn receber(
    recepcao: Recepcao,
    lugar: Virtual,
    cabem: u32,
    deixar: Option<bool>,
    prazo: Option<u64>,
) -> Result<(), Erro> {
    // Depois da mensagem vão oito bytes: o tipo deste rabicho e o tamanho dele.
    const RABICHO: [u8; 8] = [0, 0, 0, 0, 8, 0, 0, 0];
    let escrever = |bytes: &[u8], posicao: u32| {
        let destino = Virtual(lugar.0.wrapping_add(posicao as u64));
        copiar_para_o_usuario(bytes, destino).map_err(|_| Erro::DestinoRuim)
    };

    let (recepcao, tamanho) = recepcao.esperar(prazo).ok_or(Erro::NadaChegou)?;
    let nome = com_portas(|p| p.nomes.nome_de_quem_recebe(recepcao));
    let coube = tamanho + RABICHO.len() as u32 <= cabem;
    if !coube && let Some(dizer) = deixar {
        if dizer && cabem >= 16 {
            escrever(&nome.to_le_bytes(), 12)?;
        }
        if cabem >= 8 {
            escrever(&tamanho.to_le_bytes(), 4)?;
        }
        return Err(Erro::NaoCoube);
    }

    let mut cabecalho = Cabecalho { local: nome, tamanho, ..Default::default() };
    let mut resultado = Ok(());
    match recepcao.tirar() {
        Entrega::Aviso => {
            const ID_DO_AVISO: u32 = 71; // MACH_NOTIFY_SEND_ONCE
            cabecalho.id = ID_DO_AVISO;
            cabecalho.bits = codigo(Tipo::UmaVez) << 8;
        }
        Entrega::Mensagem(mut mensagem) => {
            let destino = mensagem.destino.take().expect("toda mensagem tem destino");
            cabecalho.id = mensagem.id;
            cabecalho.bits = codigo(destino.tipo()) << 8;
            destino.usado();
            if mensagem.complexa {
                cabecalho.bits |= COMPLEXA;
            }
            if coube {
                let (remota, modo) = mensagem.nome_da_resposta()?;
                cabecalho.remota = remota;
                cabecalho.bits |= modo;
                resultado = mensagem.dar_nomes();
                escrever(mensagem.corpo(), Mensagem::CABECALHO)?;
            } else {
                // Da que não coube só se aproveita o cabeçalho. O resto se
                // perde, inclusive o direito de responder.
                cabecalho.bits |= mensagem.modo_da_resposta();
                cabecalho.tamanho = Mensagem::CABECALHO;
                resultado = Err(Erro::NaoCoube);
            }
        }
    }
    let espaco = cabem.checked_sub(Mensagem::CABECALHO).ok_or(Erro::DestinoRuim)?;
    escrever(&cabecalho.bytes(), 0)?;
    escrever(&RABICHO[..RABICHO.len().min(espaco as usize)], cabecalho.tamanho)?;
    resultado
}

/// A mensagem não pôde sair. Como os nomes dela já viraram direitos, damos a
/// quem enviou os nomes desses direitos, no mesmo lugar.
fn devolver(mut mensagem: Caixa<Mensagem>, lugar: Virtual) {
    let destino = mensagem.destino.take().expect("toda mensagem tem destino");
    let mut cabecalho = Cabecalho {
        bits: codigo(destino.tipo()),
        tamanho: mensagem.tamanho,
        id: mensagem.id,
        ..Default::default()
    };
    cabecalho.remota = com_portas(|p| p.nomes.guardar(destino)).unwrap_or(NENHUMA);
    let (local, modo) = mensagem.nome_da_resposta().unwrap_or_default();
    cabecalho.local = local;
    cabecalho.bits |= modo << 8 | if mensagem.complexa { COMPLEXA } else { 0 };
    _ = mensagem.dar_nomes();
    // O programa acabou de nos dar este endereço para ler. Se não dá para
    // escrever nele, não há o que fazer: o erro que importa é outro.
    _ = copiar_para_o_usuario(&cabecalho.bytes(), lugar);
    let depois = Virtual(lugar.0 + Mensagem::CABECALHO as u64);
    _ = copiar_para_o_usuario(mensagem.corpo(), depois);
}
