# 0013: Avisos do Windows invisíveis, mas vivos

Status: Proposto (2026-12-27)

## Contexto

Com a ilha, cada notificação aparecia duas vezes. Desligar os avisos nas configurações do Windows resolveria, mas o clique deixaria de funcionar: a API de leitura não diz que tela o programa deve abrir, e muitos programas só recebem o clique enquanto o aviso está ativo.

## Decisão

- A janela dos avisos continua funcionando, transparente e sem receber o mouse, enquanto a ilha estiver à vista e houver acesso às notificações.
- O clique na ilha ou no painel é repassado ao aviso por UI Automation.
- A ilha mostra até três botões e um campo de resposta, e repassa a escolha do mesmo modo. Quem recebe o teclado é o campo do Windows, invisível; a ilha espelha o texto.
- Avisos que não cabem nisso, como os que têm lista de opções, aparecem normalmente, e a ilha não os repete.
- Vencido o aviso, o clique abre o programa.
- Ao sair ou cair, a janela volta ao normal; o guardião (ADR 0005) garante isso.

## Consequências

- Nenhuma configuração do Windows é alterada e nada é injetado em outro processo.
- Depende de nomes internos da janela de avisos do Windows 10. Se mudarem, os avisos voltam a aparecer e o clique só abre o programa.
- O Windows não informa cada letra digitada, então o aviso é relido a cada 50 ms, só enquanto o campo tem o teclado.
- Clicar na Central de Ações por programa não funciona, por isso não há como abrir a tela exata de uma notificação antiga.
