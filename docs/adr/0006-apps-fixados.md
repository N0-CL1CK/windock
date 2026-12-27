# 0006: Apps fixados em arquivo próprio

Status: Proposto (2026-12-26)

## Contexto

Fixar e reordenar acontece na dock, mas o `config.toml` é gravado só pelo app de configurações (ADR 0004). Dois programas gravando o mesmo arquivo perderiam mudanças.

## Decisão

- A dock grava a lista e a ordem em `pins.toml`, na mesma pasta do `config.toml`.
- Na primeira execução, a lista vem dos atalhos da barra do Windows; depois o arquivo manda.

## Consequências

- Cada arquivo tem um único programa que grava.
- Fixar algo na barra do Windows depois da primeira gravação não afeta a dock.
