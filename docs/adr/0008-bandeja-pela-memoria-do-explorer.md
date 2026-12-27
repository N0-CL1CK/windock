# 0008: Ícones da bandeja lidos do Explorer

Status: Proposto (2026-12-26)

## Contexto

O Windows não oferece uma forma oficial de listar os ícones da bandeja. As alternativas são ler os dados do Explorer ou substituir o Explorer como dono da bandeja.

## Decisão

- Ler os botões das barras de ferramentas do Explorer, com um buffer de dados alocado no processo dele. Nenhum código é injetado.
- Validar o que foi lido e mostrar a bandeja vazia se o formato não for reconhecido.
- Repassar o clique direto à janela dona do ícone.
- Não mostrar os ícones de rede e som do próprio Windows, que a barra já tem.

## Consequências

- Depende de uma estrutura não documentada: uma atualização do Windows pode deixar a bandeja vazia. No Windows 11 não funciona.
- O Explorer não avisa quando só a imagem de um ícone muda; a lista é relida quando o mouse chega a ela.
