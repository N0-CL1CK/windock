# 0009: Janela de configurações no mesmo executável

Status: Proposto (2026-12-26)

## Contexto

O ADR 0004 separa as configurações em outro processo e deixa a linguagem em aberto. O kit de interface em Rust já existe.

## Decisão

- A janela é escrita em Rust e abre com `macos-gui.exe --settings`, em um processo que termina ao ser fechada.
- Abrir o programa com a dock já aberta também mostra a janela.
- Só ela grava o `config.toml`, e apenas os campos que mudaram.

## Consequências

- Um único arquivo para distribuir, sem instalar outro ambiente, e o mesmo visual dos painéis.
- A dock não gasta memória com a janela.
- Os comentários do arquivo se perdem na primeira gravação.
