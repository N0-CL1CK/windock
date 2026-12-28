# Estado atual

Atualizado em 2026-12-28. Etapas 1 a 5 concluídas.

## Funciona

- **Dock:** ampliação, menu, fixar, arrastar, ocultação automática e espaço reservado. A dock e o menu acompanham o tema claro ou escuro.
- **Ícones próprios:** PNG, ICO ou ICNS na pasta `icons`, com o nome do app e, se quiser, um para cada tema.
- **Ícones próprios no Windows:** opção, desligada por padrão, que leva os mesmos ícones aos atalhos do usuário e à Lixeira, e troca também Este Computador, os discos e as pastas do usuário, com desenhos do projeto. Acompanha o tema, refaz a troca quando um instalador recria o atalho e devolve os originais ao desligar.
- **Ícone de todas as pastas:** opção à parte, que pede administrador, vale para todas as contas e reinicia o Explorador.
- **Magic lamp:** ao minimizar a janela ativa de qualquer forma e ao restaurar clicando na dock.
- **Lixeira:** esvaziar pelo menu, com a pergunta do Windows. O ícone acompanha cheia ou vazia.
- **Barra superior:** uma em cada monitor, com menu do sistema, app ativo, bandeja, rede, som, notificações e relógio. Some no monitor que tiver um app em tela cheia e desce as janelas cujo título ficou sob ela. Parar o mouse sobre um ícone mostra o nome dele.
- **Ilha dinâmica:** pílula preta no centro de cada barra; mostra música, com controles ao clicar, notificações e volume.
- **Calendário** e **menu do sistema**, com confirmação para reiniciar, desligar e sair.
- **Painéis de som e de rede**, separados da Central de Controle.
- **Central de Controle:** volume, mudo, brilho por monitor, modo escuro e música.
- **Notificações:** lista ao vivo, dispensar e limpar todas. Clicar em uma, na ilha ou no painel, abre a tela dela no programa. O aviso do Windows fica invisível enquanto a ilha está à vista, exceto os que têm lista de opções ou mais de três botões. Botões e campo de resposta funcionam na ilha.
- Barra do Windows escondida e devolvida ao sair, inclusive após queda.
- **Janela de configurações:** dock, barra e geral. Abre pelo menu da dock, pelo menu do sistema ou abrindo o programa de novo.
- **Fonte da interface** configurável, lida de uma pasta própria sem instalar no Windows. A San Francisco não acompanha o projeto: a licença da Apple não permite.
- Arquivo de configuração recarregado ao salvar, também quando editado à mão.
- Início com o Windows, ligado e desligado na janela de configurações, por um atalho na pasta Inicializar do usuário. Hoje ele aponta para `target/release`: `cargo clean` o quebra até a próxima compilação.

## Escrito, mas não testado de verdade

- Refazer o desenho depois de o gerenciador de janelas do Windows cair (testado só com o aviso simulado).
- Suspender, reiniciar, desligar, bloquear e sair da conta.
- Próxima e anterior nos controles de música (tocar e pausar foram testados).
- Clique em "Limpar tudo" na tela: a remoção em lote foi testada, só com notificações de teste.
- Confirmar o esvaziamento da Lixeira (testado até a pergunta).
- Ligar e desligar um monitor com o programa aberto, e barras em monitores de escalas diferentes.
- Janela de configurações em monitor com outra escala, e reativar o início desativado pelo Gerenciador de Tarefas.
- Magic lamp com monitores de escalas diferentes e em programas abertos como administrador.
- Início em um login real do Windows (o atalho foi testado aberto à mão).
- Bateria, Wi-Fi, Bluetooth e tela de notebook: o computador de desenvolvimento não tem.
- Clique esquerdo nos ícones da bandeja (o direito foi testado).
- Bandeja depois de um reinício do Explorer (a dock, as barras e a barra escondida foram conferidas).

## Limitações conhecidas

- Brilho mudado nos botões do próprio monitor não aparece na Central.
- Notificação dispensada pelo Windows pode continuar na lista até o painel ser aberto.
- Troca só da imagem de um ícone da bandeja aparece quando o mouse chega à bandeja.
- Desligar é completo, sem a inicialização rápida do Windows.
- Rede local sem internet aparece como desconectada.
- A bandeja não funciona no Windows 11.
- Matar o programa e o guardião juntos deixa a barra alterada: use `macos-gui.exe --restore-taskbar`.
- Volume pelas teclas aparece na ilha e também no aviso do próprio Windows.
- Uma notificação com mais de uns 7 segundos só abre o programa, não a tela exata, e perde os botões: o aviso do Windows já venceu.
- Restaurar por Alt+Tab não tem efeito. Minimizar tudo (Win+M) só anima a janela ativa.
- Com o magic lamp ligado, maximizar e fechar ficam sem a animação do Windows.
- A janela de configurações não é operável só pelo teclado.
- O ícone de todas as pastas não acompanha o tema nem uma imagem nova: é preciso desligar e ligar a opção.
- Ao desligar as opções de ícones, algum ícone antigo pode continuar na tela por um tempo: o usuário viu isso uma vez, com o registro e os atalhos já desfeitos, e sumiu depois. Causa não encontrada.
- Ícones próprios não chegam a arquivos `.exe`, a apps da Microsoft Store, a atalhos de todos os usuários (exigem administrador), a atalhos `.url` nem aos ligados a um instalador MSI.
- Fundo sem desfoque.
- Memória privada em torno de 90 MB (placa NVIDIA), acima da meta de 40 MB. Causa não investigada.

## Próximo passo

A escolher: desfoque do fundo.
