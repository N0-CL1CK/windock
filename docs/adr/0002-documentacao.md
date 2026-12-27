# 0002: Organização da documentação

Status: Aceito (2026-12-26)

## Contexto

A documentação é lida por pessoas e por IA, que não deve precisar ler tudo para achar algo.

## Decisão

1. Um arquivo pequeno por responsabilidade.
2. `docs/INDEX.md` é o índice central.
3. O `CLAUDE.md` da raiz só tem regras do projeto inteiro.
4. ADR aceito é imutável; decisões novas geram novos ADRs.
5. Regras de um módulo ficam no `CLAUDE.md` do módulo.
6. `docs/STATE.md` registra o estado atual, não o histórico.
7. O código é a fonte de verdade.
