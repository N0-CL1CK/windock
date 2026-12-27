# 0011: Ilha dinâmica em janela própria sobre a barra

Status: Proposto (2026-12-27)

## Contexto

A ilha cresce para fora da barra, que tem altura fixa e reserva espaço na tela. Redimensionar uma janela a cada quadro refaz a superfície e pisca.

## Decisão

- Janela própria, transparente e de tamanho fixo, centrada sobre a barra (`Kind::Overlay`).
- Uma região do Windows (`SetWindowRgn`) limita a parte que recebe o mouse; o resto deixa os cliques passarem.
- A ilha só lê os serviços que já existem: música, som e notificações.

## Consequências

- A animação não redimensiona nada.
- O indicador de som redesenha 10 vezes por segundo enquanto toca música. Sem música, a ilha não desenha.
- O Windows continua mostrando os próprios avisos de volume e de notificação.
