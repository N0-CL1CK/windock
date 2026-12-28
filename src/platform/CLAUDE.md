# Módulo platform

Todo acesso ao Windows que não seja desenho passa por aqui.

- `windows.rs`: janelas abertas, identidade do app, focar e minimizar.
- `shell.rs`: atalhos fixados, ícones, nomes e abertura de apps.
- `shell_icons.rs`: ícones gravados nos atalhos e no registro.
- `monitors.rs`: monitores ligados, com o principal primeiro.
- `explorer.rs`: reinício do Explorador, miniaturas guardadas e permissão de administrador, sempre a pedido do usuário.
- `events.rs`: avisos do Windows sobre janelas.
- `appbar.rs`: espaço reservado na borda da tela.
- `taskbar.rs`: esconder e devolver a barra do Windows; processo guardião.
- `thumbnail.rs`: imagem de janelas minimizadas e a animação do Windows em cada janela.
- `toast.rs`: avisos do Windows, escondidos enquanto a ilha os mostra, e o clique repassado a eles.
- `autostart.rs`: atalho que abre o programa junto com o Windows.

Serviços da barra (`power`, `network`, `audio`, `brightness`, `media`, `bluetooth`, `appearance`, `notifications`, `tray`, `trash`) seguem o mesmo contrato:

- `start()` é chamado uma vez na thread da interface e volta na hora; o trabalho fica em outra thread.
- `state()` só copia o último estado, guardado em `Shared`. `Shared::set` pede o redesenho.
- Comandos voltam na hora e nunca esperam o Windows.
- Mudanças chegam por aviso do Windows, não por consulta repetida. Recurso ausente vira `None` ou lista vazia.

Regras:

- Nunca altere a barra de tarefas sem antes gravar o estado original e ter o guardião ativo.
- Pedir espaço avisa todas as janelas do sistema. Só peça se o valor mudou, ou o aviso volta e vira um ciclo.
- Identidade do app: AUMID em apps empacotados; caminho do `.exe` em minúsculas nos demais.
- Abrir um app acontece em outra thread, para não travar a animação.
- No processo do Explorer, só leia dados (ADR 0008). Nunca crie threads nem injete código.
- Falha ao consultar uma janela ou app não derruba a dock: ignore aquele item.
