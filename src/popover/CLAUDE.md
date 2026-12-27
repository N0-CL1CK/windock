# Módulo popover

Painéis que descem da barra. Um arquivo por painel; `mod.rs` abre, posiciona e fecha.

- Cada painel define `WIDTH`, implementa `View` e informa a altura com `ui.set_height`.
- `toggle` recebe a barra de onde o painel desce; `open_on` diz qual está aberto nela.
- O menu da dock também passa por `open`: só um painel fica aberto por vez. O conteúdo dele fica em `dock/menu.rs`.
- O painel é recriado a cada abertura: o que precisa durar fica no serviço.
