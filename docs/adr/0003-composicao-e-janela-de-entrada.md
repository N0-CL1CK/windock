# 0003: DirectComposition e janela de entrada separada

Status: Proposto (2026-12-26)

## Contexto

A dock precisa de transparência por pixel, animação fluida e de não bloquear cliques na área transparente ao redor.

## Decisão

- Uma janela de desenho (canvas) usa DirectComposition e Direct2D e ignora o mouse.
- Uma janela de entrada, quase invisível e do tamanho da dock, recebe o mouse.

## Consequências

- O canvas tem tamanho fixo; ampliar não redimensiona a superfície.
- As duas janelas precisam ser mostradas, escondidas e posicionadas juntas.
- A mesma base serve para a barra superior e para o efeito magic lamp.
