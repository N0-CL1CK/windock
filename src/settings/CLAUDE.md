# Módulo settings

Janela de configurações, em processo próprio (`--settings`). Fala com a dock só pelo `config.toml`.

- `mod.rs`: abre o processo, cria e posiciona a janela. `view.rs`: abas, opções e gravação.

Regras:

- Não use aqui a dock, a barra nem os serviços delas: neste processo eles não existem. Só o tema é iniciado.
- `draw` altera só os valores em memória; gravar e abrir programas fica em `View::ui`. Os testes clicam em `draw`.
- Uma opção nova entra em `src/config.rs`, em `docs/CONFIG.md` e na aba dela.
- Mudou o número de linhas da aba da dock, ajuste `MAX_HEIGHT`; o teste acusa.
