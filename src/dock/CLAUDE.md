# Módulo dock

- `layout.rs`: só matemática, sem chamadas ao Windows. Toda mudança aqui precisa de teste.
- `items.rs`: itens da dock e a união de apps fixados com janelas abertas.
- `view.rs`: desenha; não altera estado.
- `custom.rs`: ícones da pasta do usuário, que têm preferência sobre os do Windows. Nunca inclua no projeto ícones de terceiros sem conferir a licença.
- `menu.rs`: menu do botão direito, um painel do kit `ui`; informa a escolha e não executa nada.
- `pins.rs`: leitura e gravação dos apps fixados.
- `mod.rs`: janelas, mensagens e animação.

Regras:

- O ponto sob o cursor não se desloca ao ampliar. A largura clicável é a da dock em repouso.
- O estado fica em um `RefCell`. Não o mantenha emprestado durante chamadas que processam mensagens, como abrir ou ativar uma janela.
- Sem animação ativa, nada é desenhado.
- Identifique itens pela chave, não pela posição, entre uma mensagem e outra: a lista pode mudar no meio de um clique.
