#!/usr/bin/env bash
# Gera os programas de teste em build/programas/.
set -euo pipefail
cd "$(dirname "$0")"
saida=../build/programas
rm -rf "$saida"
mkdir -p "$saida"
for fonte in *.s; do
    nome=${fonte%.s}
    as --64 -o "$saida/$nome.o" "$fonte"
    ld -m elf_x86_64 -Ttext=0 -e inicio --oformat binary -o "$saida/$nome.bin" "$saida/$nome.o"
    python3 macho.py "$saida/$nome.bin" "$saida/$nome"
    rm "$saida/$nome.o" "$saida/$nome.bin"
done
