# Procedência

De onde vem cada número ou formato que o kernel não inventou. Anotamos valores e regras, nunca código. Todo grão novo acrescenta suas linhas aqui.

| Item | Onde é usado | Origem |
| --- | --- | --- |
| Marca de revisão do protocolo e estado da CPU no início | `limine.rs`, `main.rs` | [Protocolo de boot do Limine](https://github.com/limine-bootloader/limine-protocol/blob/509d88368e72cd76b6e334a293640d51dc34e253/PROTOCOL.md) |
| Registradores do 16550 e endereço da COM1 | `serial.rs` | Documentação pública do chip 16550 e convenção do PC |
| Porta `0xf4` e código de saída | `cpu.rs`, `xerem.sh` | Dispositivo `isa-debug-exit` do QEMU |
