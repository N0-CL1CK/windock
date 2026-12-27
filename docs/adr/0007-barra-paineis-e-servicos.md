# 0007: Barra superior, painéis e serviços

Status: Proposto (2026-12-26)

## Contexto

A barra e seus painéis mostram dados de muitas fontes do Windows, algumas lentas (brilho por DDC/CI leva centenas de milissegundos). Nada disso pode travar a dock.

## Decisão

- Dock, barra e painéis ficam no mesmo processo e na mesma thread, com um só loop de mensagens e um só dispositivo gráfico.
- Cada fonte é um serviço com thread própria e o mesmo contrato: `start`, `state` e comandos que voltam na hora.
- A interface usa um kit próprio de modo imediato (`src/ui`), redesenhado só após um evento.
- A barra é uma janela comum que reserva espaço no topo; painéis recebem o foco e fecham ao perdê-lo.

## Consequências

- Um serviço lento ou ausente só afeta o próprio trecho da tela.
- As telas podem ser conferidas em testes, por imagem, sem abrir janelas.
- Uma falha grave na barra derruba também a dock; o guardião (ADR 0005) devolve a barra do Windows.
