# Módulo island

Ilha no centro de cada barra superior, uma por monitor. A barra informa onde ela fica e se aparece (`follow`).

- `mod.rs`: novidades (`update`), o que mostrar (`choose`), desenho e cliques (`draw`).
- `motion.rs`: só matemática, sem chamadas ao Windows. Toda mudança aqui precisa de teste.

Regras:

- Prioridade: controles abertos, notificação, volume, música, vazia.
- `draw` só desenha e devolve o pedido; executar fica em `View::ui`. Os testes passam dados e hora próprios.
- O que já existia ao abrir, ou mudou com a ilha escondida, não é novidade.
- Se o painel que mostra a mesma informação está aberto, a ilha não a repete.
- Uma notificação com botões fica até o aviso do Windows sair, e outra não a substitui durante a digitação.
- Parada e sem música, a ilha não pode pedir quadros nem temporizador. Tocando, desenha na taxa do monitor.
- Um estado novo entra em `Show`, com tamanho que caiba em `CANVAS` e prazo em `deadline`.
