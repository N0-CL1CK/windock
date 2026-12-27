# Módulo ui

Kit de interface da barra, dos painéis e da janela de configurações. Não conhece os serviços nem a dock.

- `mod.rs`: `Ui` (desenho, mouse, pedidos) e a captura fora da tela dos testes.
- `widgets.rs`: componentes prontos. `window.rs`: janelas. `theme.rs`: cores.

Regras:

- Cada quadro chama `View::ui`, que desenha e trata o mouse na mesma passada. Um quadro só acontece após um evento, `ui::post_wake`, `animate` ou `wake_in`.
- `View::ui` nunca espera por nada: lê `state()` dos serviços e envia comandos.
- Cada quadro recebe no máximo uma tecla, em `ui.key`. Esc fecha o painel e não chega à `View`.
- Ao fechar, o painel devolve o foco a quem o tinha; `close_to` escolhe outro destino.
- `Kind::Overlay` é transparente e só recebe o mouse dentro de `set_region`.
- Em `Kind::Window`, o topo de `TITLE_BAR` pixels é desenhado pelo kit; o conteúdo começa abaixo dele.
- Medidas em pixels a 100%; a escala do monitor já é aplicada.
- Use só cores de `ui.theme`, e confira os temas claro e escuro com `ui::snapshot`.
