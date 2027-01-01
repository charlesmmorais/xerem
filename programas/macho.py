#!/usr/bin/env python3
"""Embrulha código de máquina em um executável Mach-O estático para x86_64.

Uso: macho.py codigo.bin saida

O ponto de entrada é o primeiro byte do código. O arquivo tem só o
necessário: um cabeçalho, dois segmentos e o estado inicial da thread.
"""
import os
import struct
import sys

PAGINA = 4096
BASE = 0x1_0000_0000  # os 4 GiB de baixo ficam reservados: ponteiro nulo falha
LER, EXECUTAR = 1, 4


def segmento(nome, endereco, tam_memoria, tam_arquivo, protecao):
    LC_SEGMENT_64 = 0x19
    return struct.pack(
        "<II16sQQQQiiII", LC_SEGMENT_64, 72, nome,
        endereco, tam_memoria, 0, tam_arquivo, protecao, protecao, 0, 0)


def thread(entrada):
    LC_UNIXTHREAD, ESTADO_X86_64, PALAVRAS = 0x5, 4, 42
    registradores = [0] * 21  # rax, rbx, ..., r15, rip, rflags, cs, fs, gs
    registradores[16] = entrada  # rip
    return struct.pack("<IIII21Q", LC_UNIXTHREAD, 16 + PALAVRAS * 4,
                       ESTADO_X86_64, PALAVRAS, *registradores)


def montar(codigo):
    TAM_CABECALHO = 32
    TAM_COMANDOS = 72 + 72 + 184
    inicio = TAM_CABECALHO + TAM_COMANDOS
    tamanho = -(-(inicio + len(codigo)) // PAGINA) * PAGINA

    comandos = (
        segmento(b"__PAGEZERO", 0, BASE, 0, 0)
        + segmento(b"__TEXT", BASE, tamanho, tamanho, LER | EXECUTAR)
        + thread(BASE + inicio))
    assert len(comandos) == TAM_COMANDOS

    MAGICO_64, X86_64, TODOS, EXECUTAVEL, SEM_PENDENCIAS = 0xFEEDFACF, 0x01000007, 3, 2, 1
    cabecalho = struct.pack("<8I", MAGICO_64, X86_64, TODOS, EXECUTAVEL,
                            3, len(comandos), SEM_PENDENCIAS, 0)
    return (cabecalho + comandos + codigo).ljust(tamanho, b"\0")


if __name__ == "__main__":
    with open(sys.argv[1], "rb") as origem:
        binario = montar(origem.read())
    with open(sys.argv[2], "wb") as destino:
        destino.write(binario)
    os.chmod(sys.argv[2], 0o755)
