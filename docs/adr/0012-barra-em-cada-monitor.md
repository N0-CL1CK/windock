# 0012: Uma barra completa em cada monitor

Status: Proposto (2026-12-27)

## Contexto

A barra existia só no monitor principal. Monitores são ligados e desligados com o programa aberto, e o guardião (ADR 0005) precisa conhecer toda janela que reserva espaço na tela.

## Decisão

- Cada monitor tem a própria janela de barra e a própria ilha, com o mesmo conteúdo. A dock continua só no principal.
- As barras são numeradas: 0 é a do principal; as outras seguem a posição dos monitores.
- A janela de um monitor desligado é escondida e reaproveitada, nunca destruída.
- Quando surge uma janela nova, um guardião novo, que conhece todas, substitui o anterior.
- Tela cheia é avaliada por monitor, pela janela que está à frente nele, mesmo que a ativa esteja em outro.

## Consequências

- Um vídeo em tela cheia em um monitor esconde só a barra dele.
- Um painel abre na tela em que foi clicado; continua havendo só um aberto por vez.
- Notificações e volume aparecem na ilha de todos os monitores.
