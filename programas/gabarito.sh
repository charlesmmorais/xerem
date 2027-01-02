#!/usr/bin/env bash
# Roda os programas de teste no XNU de verdade e mostra o que ele responde.
#
# Usa o PureDarwin 2026.12, um sistema aberto montado sobre o XNU da Apple.
# Baixa 62 MB na primeira vez e leva alguns minutos, porque o QEMU emula tudo.
# Precisa de: qemu-system-x86, ovmf, zstd, e2fsprogs, curl.
set -euo pipefail
cd "$(dirname "$0")"
./montar.sh
mkdir -p ../build/gabarito
cd ../build/gabarito

ARQUIVO=puredarwin-minimal-2026.12.20261212.1945.24f0058-x86_64.img.zst
SOMA=f48cfac231e536431e8c4cfeb56b1c093390d068d7906f28e904b373483a6a86
RAIZ_INICIO=124928   # setor em que começa a partição raiz (ext4)
RAIZ_TAMANHO=925696  # em setores

[ -f "$ARQUIVO" ] || curl -fL -o "$ARQUIVO" \
    "https://github.com/PureDarwin/PureDarwin/releases/download/v2026.12/$ARQUIVO"
echo "$SOMA  $ARQUIVO" | sha256sum -c --quiet
zstd -dqf "$ARQUIVO" -o disco.img
dd if=disco.img of=raiz.ext4 bs=512 skip=$RAIZ_INICIO count=$RAIZ_TAMANHO status=none

# Dentro do PureDarwin, um serviço roda cada programa e escreve no console.
# A saída vai como md5 porque o console apaga o oitavo bit dos acentos.
cat > rodar.sh <<'FIM'
#!/bin/zsh
exec >/dev/console 2>&1
echo "XEREM sistema $(uname -v)"
for p in /xerem/*; do
  /xerem/medir $p < /dev/null > /tmp/saida 2>&1 3> /tmp/fim
  echo "XEREM resultado ${p:t} $(cat /tmp/fim) $(md5sum < /tmp/saida | cut -c1-32)"
  while IFS= read -r linha || [ -n "$linha" ]; do
    echo "XEREM texto ${p:t}: $linha"
  done < /tmp/saida
done
echo "XEREM fim"
FIM
cat > servico.plist <<'FIM'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>Label</key><string>org.xerem.gabarito</string>
<key>ProgramArguments</key><array><string>/bin/zsh</string><string>/bin/xerem-rodar</string></array>
<key>RunAtLoad</key><true/>
</dict></plist>
FIM

{
    instalar() { # origem destino modo
        echo "write $1 $2"
        echo "set_inode_field $2 mode $3"
        echo "set_inode_field $2 uid 0"
        echo "set_inode_field $2 gid 0"
    }
    echo "mkdir /xerem"
    for p in ../programas/*; do instalar "$p" "/xerem/$(basename "$p")" 0100755; done
    instalar rodar.sh /bin/xerem-rodar 0100755
    instalar servico.plist /System/Library/LaunchDaemons/org.xerem.gabarito.plist 0100644
} > comandos
debugfs -w -f comandos raiz.ext4 > debugfs.log 2>&1
dd if=raiz.ext4 of=disco.img bs=512 seek=$RAIZ_INICIO conv=notrunc status=none

cp /usr/share/OVMF/OVMF_VARS_4M.fd variaveis.fd
rm -f serial.txt
qemu-system-x86_64 -machine q35 -cpu IvyBridge,vendor=GenuineIntel -m 4096 \
    -fw_cfg name=opt/ovmf/X-PciMmio64Mb,string=2048 \
    -drive if=pflash,format=raw,unit=0,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd \
    -drive if=pflash,format=raw,unit=1,file=variaveis.fd \
    -device ich9-ahci,id=sata -drive if=none,id=disco,file=disco.img,format=raw \
    -device ide-hd,bus=sata.0,drive=disco \
    -display none -serial file:serial.txt -no-reboot 2> qemu.log &
qemu=$!
trap 'kill $qemu 2>/dev/null || true' EXIT

echo "Ligando o PureDarwin..."
for _ in $(seq 180); do
    if grep -aq 'XEREM fim' serial.txt 2>/dev/null; then break; fi
    sleep 5
done
grep -aq 'XEREM fim' serial.txt || { echo "erro: o teste não terminou; veja build/gabarito/serial.txt" >&2; exit 1; }

tr -d '\r' < serial.txt | grep -a 'XEREM sistema' | sed 's/.*XEREM sistema //'
tr -d '\r' < serial.txt | grep -ao 'XEREM resultado .*' | cut -d' ' -f3- | sort > obtido.txt
tr -d '\r' < serial.txt | grep -ao 'XEREM texto .*' | cut -d' ' -f3- > textos.txt
if diff ../../programas/esperado.txt obtido.txt; then
    echo "ok     o XNU respondeu como em programas/esperado.txt"
else
    echo "FALHOU o XNU respondeu diferente do registrado" >&2
    exit 1
fi
