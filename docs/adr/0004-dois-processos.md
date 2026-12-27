# 0004: Dock e configurações em processos separados

Status: Proposto (2026-12-26)

## Contexto

A dock deve ser leve e ficar sempre aberta. A tela de configurações é usada raramente.

## Decisão

- A dock (Rust) roda em segundo plano e apenas lê o arquivo de configuração.
- Um app separado grava esse arquivo e só fica aberto durante o uso.
- O arquivo TOML é o contrato entre os dois.

## Consequências

- O app de configurações pode usar outra linguagem, a decidir em outro ADR.
- Mudar o formato do arquivo exige cuidado com a compatibilidade.
