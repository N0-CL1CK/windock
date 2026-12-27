# MacOS GUI

Interface no estilo macOS para Windows 10+, em Rust nativo.

Antes de abrir qualquer outra documentação, consulte [docs/INDEX.md](docs/INDEX.md) e leia só o que a tarefa pede.

## Regras globais

- O código é a fonte de verdade. Se a documentação divergir, confira a implementação e corrija a documentação.
- ADR aceito não é editado. Uma decisão nova gera um novo ADR que substitui o anterior.
- Regras de um módulo ficam no `CLAUDE.md` do próprio módulo, não aqui.
- Ao concluir uma etapa, reescreva [docs/STATE.md](docs/STATE.md) com o estado atual. Não acumule histórico.
- O processo fica aberto o dia todo: reaja a eventos do Windows, nunca faça polling.
- Não modificar arquivos do sistema nem injetar código em outros processos.

## Comandos

- Testes: `cargo test`
- Lint: `cargo clippy --all-targets`
- Executar: `cargo run --release`
