# Módulo lamp

Efeito ao minimizar e ao restaurar pela dock.

- `shape.rs`: só matemática, sem chamadas ao Windows. Toda mudança aqui precisa de teste.
- `mod.rs`: camada, tempo e desenho. A captura fica em `platform/thumbnail.rs`.

Regras:

- Linhas em pixels inteiros: em posição quebrada elas saem meio transparentes.
- Só um efeito por vez. Interrompido ao restaurar, ele ainda precisa trazer a janela de volta.
- Ao terminar, solte a imagem e chame `render::trim`.
- Não chame `minimize` com a dock emprestada.
