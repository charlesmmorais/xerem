#!/usr/bin/env python3
"""Compara o que os programas fizeram no Xerém com o que fizeram no XNU.

Uso: conferir.py saida_da_serial esperado.txt

Na serial, a saída de cada programa fica entre "--- nome" e "--- nome: fim", em que
o fim é "saiu 7" ou "sinal 11".
"""
import hashlib
import pathlib
import re
import sys

serial = pathlib.Path(sys.argv[1]).read_bytes().replace(b"\r\n", b"\n")
obtido = [
    f"{nome.decode()} {fim.decode()} {hashlib.md5(saida).hexdigest()}"
    for nome, saida, fim in re.findall(
        rb"^--- ([\w-]+)\n(.*?)--- \1: ([^\n]*)\n", serial, re.S | re.M)]
esperado = pathlib.Path(sys.argv[2]).read_text().splitlines()

diferentes = sorted(set(obtido) ^ set(esperado))
for linha in diferentes:
    print(f"    {'Xerém' if linha in obtido else 'XNU  '}  {linha}")
if diferentes or len(obtido) != len(esperado):
    sys.exit(1)
print(f"       {len(obtido)} programas com a mesma resposta do XNU")
