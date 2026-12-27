# Módulo bar

- `mod.rs`: uma janela por monitor, posição, espaço reservado e montagem.
- `left.rs`: menu do sistema e app ativo. `status.rs`: ícones de estado e relógio. `tray.rs`: bandeja.
- `label.rs`: nome do ícone sob o mouse, em janela própria. Todo ícone novo chama `label::name`.

Regras:

- Cada trecho do lado direito recebe onde pode terminar e devolve onde começou.
- Cada barra é conhecida pelo número (0 é a do monitor principal). O que é de uma só, como painel aberto e etiqueta, leva esse número; o que vem dos serviços é igual em todas.
- Não desenhe nem mostre janelas com `BARS` emprestado: o desenho lê a configuração.
- As janelas existem mesmo com a barra desligada, porque o guardião precisa conhecê-las. A de um monitor desligado fica guardada; nunca a destrua.
- O Windows só respeita o espaço da barra em janelas maximizadas. As outras são descidas por `uncover`, no máximo uma vez por segundo cada, para não disputar com um programa que as reposiciona.
