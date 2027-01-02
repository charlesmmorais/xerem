#!/usr/bin/env bash
# Gera os programas em build/programas/: os de assembly, que estão aqui, e os de
# Rust, que estão em src/bin.
set -euo pipefail
cd "$(dirname "$0")"
rm -rf ../build/programas # para não sobrar programa que já não existe
mkdir -p ../build/programas ../build/elf

for fonte in *.s; do
    nome=${fonte%.s}
    as --64 -o "../build/elf/$nome.o" "$fonte"
    ld -m elf_x86_64 -T programa.ld -z max-page-size=4096 \
        -o "../build/elf/$nome" "../build/elf/$nome.o"
    python3 macho.py "../build/elf/$nome" "../build/programas/$nome"
done

cargo build --release --quiet
for fonte in src/bin/*.rs; do
    nome=$(basename "$fonte" .rs)
    python3 macho.py "target/x86_64-unknown-none/release/$nome" "../build/programas/$nome"
done
