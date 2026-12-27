# 0005: Substituir a barra de tarefas com um processo guardião

Status: Proposto (2026-12-26)

## Contexto

A dock ocupa o lugar da barra do Windows. Se ela cair com a barra escondida, o usuário fica sem barra e com espaço da tela preso.

## Decisão

- Pôr a barra em ocultação automática, para liberar o espaço, e esconder as janelas dela em todos os monitores.
- Gravar o estado original em `%LOCALAPPDATA%\macos-gui\taskbar.restore` antes de alterar algo.
- Um processo guardião (o mesmo `.exe`) espera o fim da dock e desfaz tudo.
- `macos-gui.exe --restore-taskbar` desfaz manualmente, se os dois forem mortos juntos.

## Consequências

- Nenhum arquivo do sistema é alterado e nada é injetado no Explorer.
- Um segundo processo fica aberto, dormindo.
- Os ícones da bandeja só aparecem ao mostrar a barra do Windows pelo menu da dock, até existir a barra superior.
