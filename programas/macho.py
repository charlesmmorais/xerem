#!/usr/bin/env python3
"""Converte um executável ELF estático de x86_64 em Mach-O.

Uso: macho.py programa.elf saida

Os montadores e compiladores do Linux produzem ELF. Os dois formatos dizem a
mesma coisa com palavras diferentes: que trecho do arquivo vai para que
endereço, com que permissão, e por onde começar. Aqui só trocamos as palavras.
"""
import os
import struct
import sys

PAGINA = 4096
BASE = 0x1_0000_0000  # os 4 GiB de baixo ficam reservados: ponteiro nulo falha
LER, ESCREVER, EXECUTAR = 1, 2, 4


def ler_elf(elf):
    """Devolve o ponto de entrada e a lista (endereço, permissão, bytes, tamanho)."""
    assert elf[:6] == b"\x7fELF\x02\x01", "não é um ELF de 64 bits"
    entrada, tabela = struct.unpack_from("<QQ", elf, 24)
    tamanho, quantos = struct.unpack_from("<HH", elf, 54)
    partes = []
    for i in range(quantos):
        tipo, modo, inicio, endereco, _, no_arquivo, na_memoria, _ = struct.unpack_from(
            "<IIQQQQQQ", elf, tabela + i * tamanho)
        CARREGAR = 1
        if tipo == CARREGAR and na_memoria:
            # O ELF usa 4 para ler e 1 para executar; o Mach-O, o contrário.
            permissao = (modo & 2) | (modo >> 2 & 1) | (modo & 1) << 2
            partes.append((endereco, permissao, elf[inicio:inicio + no_arquivo], na_memoria))
    return entrada, partes


def paginas(tamanho):
    return -(-tamanho // PAGINA) * PAGINA


def segmento(nome, endereco, tam_memoria, inicio, tam_arquivo, protecao):
    LC_SEGMENT_64 = 0x19
    return struct.pack(
        "<II16sQQQQiiII", LC_SEGMENT_64, 72, nome,
        endereco, tam_memoria, inicio, tam_arquivo, protecao, protecao, 0, 0)


def thread(entrada):
    LC_UNIXTHREAD, ESTADO_X86_64, PALAVRAS = 0x5, 4, 42
    registradores = [0] * 21  # rax, rbx, ..., r15, rip, rflags, cs, fs, gs
    registradores[16] = entrada  # rip
    return struct.pack("<IIII21Q", LC_UNIXTHREAD, 16 + PALAVRAS * 4,
                       ESTADO_X86_64, PALAVRAS, *registradores)


def montar(entrada, partes):
    # O código começa na segunda página. A primeira leva o cabeçalho e é
    # carregada junto com ele, no mesmo segmento.
    (endereco, permissao, codigo, _), *resto = partes
    assert endereco == BASE + PAGINA and permissao == LER | EXECUTAR
    corpo = bytearray(PAGINA) + codigo
    corpo += bytes(paginas(len(corpo)) - len(corpo))
    comandos = [segmento(b"__PAGEZERO", 0, BASE, 0, 0, 0),
                segmento(b"__TEXT", BASE, len(corpo), 0, len(corpo), permissao)]

    for endereco, permissao, conteudo, na_memoria in resto:
        nome = b"__DATA" if permissao & ESCREVER else b"__CONST"
        inicio = len(corpo)
        corpo += conteudo
        corpo += bytes(paginas(len(corpo)) - len(corpo))
        comandos.append(segmento(nome, endereco, paginas(na_memoria), inicio,
                                 len(corpo) - inicio, permissao))
    comandos.append(thread(entrada))

    MAGICO_64, X86_64, TODOS, EXECUTAVEL, SEM_PENDENCIAS = 0xFEEDFACF, 0x01000007, 3, 2, 1
    lista = b"".join(comandos)
    cabecalho = struct.pack("<8I", MAGICO_64, X86_64, TODOS, EXECUTAVEL,
                            len(comandos), len(lista), SEM_PENDENCIAS, 0) + lista
    assert len(cabecalho) <= PAGINA
    corpo[:len(cabecalho)] = cabecalho
    return corpo


if __name__ == "__main__":
    with open(sys.argv[1], "rb") as origem:
        binario = montar(*ler_elf(origem.read()))
    with open(sys.argv[2], "wb") as destino:
        destino.write(binario)
    os.chmod(sys.argv[2], 0o755)
