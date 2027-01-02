#!/usr/bin/env bash
# Compila, roda e testa o Xerém.
#
#   ./xerem.sh rodar     abre no QEMU; para sair: Ctrl+A, depois X
#   ./xerem.sh testar    confere a saída em vários cenários
#   ./xerem.sh compilar  só gera build/xerem.iso
set -euo pipefail
cd "$(dirname "$0")"

LIMINE=build/limine
LIMINE_TAG=v9.6.7-binary
LIMINE_COMMIT=ee5d29cd0a8034612dcd1df3f00052480db785c5

baixar_limine() {
    if [ ! -d "$LIMINE" ]; then
        mkdir -p build
        rm -rf "$LIMINE.parcial"
        git -c advice.detachedHead=false clone -q --depth 1 --branch "$LIMINE_TAG" \
            https://github.com/limine-bootloader/limine.git "$LIMINE.parcial"
        mv "$LIMINE.parcial" "$LIMINE"
    fi
    if [ "$(git -C "$LIMINE" rev-parse HEAD)" != "$LIMINE_COMMIT" ]; then
        echo "erro: o Limine baixado não é a versão esperada; apague $LIMINE" >&2
        exit 1
    fi
    make -s -C "$LIMINE"
}

# Os argumentos vão para o cargo (ex.: --features teste).
compilar() {
    baixar_limine
    ./programas/montar.sh
    (cd kernel && cargo build --release "$@")
    local raiz=build/iso
    rm -rf "$raiz"
    mkdir -p "$raiz/boot/limine" "$raiz/EFI/BOOT"
    cp kernel/target/x86_64-unknown-none/release/xerem "$raiz/boot/"
    cp -r build/programas "$raiz/boot/"
    { # cada programa vira um arquivo que o Limine entrega ao kernel
        cat limine.conf
        for p in build/programas/*; do echo "    module_path: boot():/boot/programas/${p##*/}"; done
    } > "$raiz/boot/limine/limine.conf"
    cp "$LIMINE"/limine-bios.sys "$LIMINE"/limine-bios-cd.bin \
        "$LIMINE"/limine-uefi-cd.bin "$raiz/boot/limine/"
    cp "$LIMINE/BOOTX64.EFI" "$raiz/EFI/BOOT/"
    xorriso -report_about WARNING -as mkisofs -R -J \
        -b boot/limine/limine-bios-cd.bin -no-emul-boot -boot-load-size 4 -boot-info-table \
        --efi-boot boot/limine/limine-uefi-cd.bin -efi-boot-part --efi-boot-image \
        --protective-msdos-label "$raiz" -o build/xerem.iso
    "$LIMINE/limine" bios-install build/xerem.iso 2>/dev/null
}

QEMU=(qemu-system-x86_64 -M q35 -m 256M -cdrom build/xerem.iso -no-reboot)

firmware_uefi() {
    local f
    for f in /usr/share/OVMF/OVMF_CODE_4M.fd /usr/share/OVMF/OVMF_CODE.fd \
        /usr/share/edk2/x64/OVMF_CODE.4m.fd /usr/share/edk2/ovmf/OVMF_CODE.fd; do
        if [ -f "$f" ]; then echo "$f"; return; fi
    done
    echo "erro: firmware UEFI não encontrado; instale o pacote ovmf" >&2
    return 1
}

# testar_em NOME CÓDIGO TEXTO [opções extras do QEMU]
testar_em() {
    local nome=$1 esperado=$2 texto=$3 saida="build/saida-$1.txt" codigo=0
    shift 3
    timeout 90 "${QEMU[@]}" "$@" -display none -serial "file:$saida" \
        -device isa-debug-exit,iobase=0xf4,iosize=0x04 || codigo=$?
    if [ "$codigo" -eq "$esperado" ] && grep -aq "$texto" "$saida"; then
        echo "ok     $nome"
    else
        echo "FALHOU $nome (código $codigo); saída em $saida:"
        cat "$saida"
        return 1
    fi
}

# Digita no shell como uma pessoa: espera o convite antes de cada comando.
testar_shell() {
    local saida=build/saida-shell.txt codigo=0
    : > "$saida"
    esperar() { # texto quantas-vezes
        for _ in $(seq 300); do
            if [ "$(grep -ac "$1" "$saida")" -ge "$2" ]; then return; fi
            sleep 0.2
        done
    }
    # Os testes de antes também mostram convites. Contamos a partir daqui.
    {
        esperar 'Digite ajuda' 1
        local antes
        antes=$(sed '/Digite ajuda/,$d' "$saida" | grep -ac 'xerem\$ ')
        esperar 'xerem\$ ' $((antes + 1))
        printf 'echo ola, tecladi\177o | cat\r' # \177 é o Backspace
        esperar 'xerem\$ ' $((antes + 2))
        printf 'cat\reste texto volta\r\004' # Ctrl+D encerra a entrada do cat
        esperar 'xerem\$ ' $((antes + 3))
        # Mais programas do que o kernel aceita. O shell precisa se recuperar.
        local i fila='echo nada'
        for i in $(seq 25); do fila="$fila | cat"; done
        for i in 4 5 6; do
            printf '%s\r' "$fila"
            esperar 'xerem\$ ' $((antes + i))
        done
        printf 'echo ainda aqui | cat\r'
        esperar 'xerem\$ ' $((antes + 7))
        printf 'servicos cliente\r' # dentro do iniciador que roda o shell
        esperar 'xerem\$ ' $((antes + 8))
        printf 'exit 5\r'
        esperar 'Fim do shell' 1 # mantém a serial aberta até o fim
    } | timeout 90 "${QEMU[@]}" -display none -serial stdio \
        -device isa-debug-exit,iobase=0xf4,iosize=0x04 > "$saida" || codigo=$?
    tr -d '\r' < "$saida" > "$saida.limpa"
    if grep -aqx 'ola, teclado' "$saida.limpa" &&
        [ "$(grep -acx 'este texto volta' "$saida.limpa")" -eq 2 ] && # o eco e a cópia
        [ "$(grep -ac '^sh: erro' "$saida.limpa")" -eq 3 ] &&
        grep -aqx 'ainda aqui' "$saida.limpa" &&
        grep -aqx '30 + 1 = 31, atendimento 3' "$saida.limpa" &&
        grep -aqx 'Fim do shell: saiu 5' "$saida.limpa"; then
        echo "ok     shell"
    else
        echo "FALHOU shell (código $codigo); saída em $saida:"
        tail -20 "$saida"
        return 1
    fi
}

# O QEMU sai com (valor * 2) + 1: sucesso 0x10 vira 33, falha 0x11 vira 35.
SUCESSO=33
PANICO=35

case "${1:-}" in
    compilar) compilar ;;
    rodar) compilar; exec "${QEMU[@]}" -nographic ;;
    testar)
        uefi=$(firmware_uefi)
        compilar --features teste
        testar_em bios $SUCESSO "O kernel continua de pé"
        ./programas/conferir.py build/saida-bios.txt programas/esperado.txt
        testar_em uefi $SUCESSO "O kernel continua de pé" \
            -drive "if=pflash,unit=0,format=raw,readonly=on,file=$uefi"
        ./programas/conferir.py build/saida-uefi.txt programas/esperado.txt
        # Com mais RAM, parte dela fica acima de 4 GiB e a janela física cresce.
        testar_em muita-ram $SUCESSO "O kernel continua de pé" -m 5G
        compilar --features teste-shell
        testar_shell
        compilar --features teste-estouro
        testar_em estouro $PANICO "falta dupla"
        ;;
    *) sed -n '2,6p' "$0" | cut -c3-; exit 1 ;;
esac
