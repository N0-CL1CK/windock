# 0010: Magic lamp com a miniatura do Windows

Status: Proposto (2026-12-26)

## Contexto

O aviso de que uma janela foi minimizada só chega depois que ela some, e o Windows já faz uma animação própria. Não injetamos código em outros programas.

## Decisão

- A imagem vem da miniatura que o Windows guarda de cada janela, mostrada em uma janela nossa e copiada dela.
- A animação do Windows é desligada janela por janela (`DWMWA_TRANSITIONS_FORCEDISABLED`), nunca no ajuste geral do sistema.
- A deformação é desenhada em linhas de 1 pixel, em uma camada atrás da dock.

## Consequências

- Funciona com qualquer forma de minimizar, sem a borda amarela da captura de tela do Windows 10.
- As janelas também perdem as animações do Windows ao maximizar e fechar enquanto o efeito está ligado.
- Ao sair, a dock devolve a animação a todas as janelas; se ela cair, o guardião faz isso.
- Janelas que recusam a mudança ficam com a animação do Windows.
