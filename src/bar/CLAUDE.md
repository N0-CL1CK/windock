# Módulo bar

- `mod.rs`: janela, posição, espaço reservado e montagem.
- `left.rs`: menu do sistema e app ativo. `status.rs`: ícones de estado e relógio. `tray.rs`: bandeja.
- `label.rs`: nome do ícone sob o mouse, em janela própria. Todo ícone novo chama `label::name`.

Regras:

- Cada trecho do lado direito recebe onde pode terminar e devolve onde começou.
- Não desenhe nem mostre janelas com `BAR` emprestado: o desenho lê a configuração.
- A janela existe mesmo com a barra desligada, porque o guardião precisa conhecê-la.
- O Windows só respeita o espaço da barra em janelas maximizadas. As outras são descidas por `uncover`, no máximo uma vez por segundo cada, para não disputar com um programa que as reposiciona.
