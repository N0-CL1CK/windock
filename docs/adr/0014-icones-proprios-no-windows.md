# 0014: Ícones próprios nos atalhos, nas pastas e na Lixeira

Status: Proposto (2026-12-28)

## Contexto

Os ícones da pasta `icons` só apareciam na dock. O Windows não tem um lugar único para trocar ícones: cada atalho guarda o seu, a Lixeira, Este Computador, os discos e as pastas do usuário usam o registro, e o de um `.exe` fica dentro dele. O da pasta comum só muda para todas de uma vez com administrador; no registro do usuário, o Windows ignora a troca.

## Decisão

- Uma opção, desligada por padrão, troca o ícone dos atalhos de programas do usuário, da Lixeira, de Este Computador, dos discos fixos e das pastas do usuário, como Downloads.
- Uma segunda opção troca o ícone de todas as pastas comuns, com dois valores no registro do computador. O Windows pede administrador no clique, e só um processo curto roda com essa permissão. Trocar pasta por pasta, com um `desktop.ini` em cada, foi tentado e abandonado: deixava pastas de fora.
- Com ela, as prévias do conteúdo das pastas são desligadas, as miniaturas guardadas são apagadas e o Explorador é reiniciado. Sem isso, o Windows continuaria mostrando pastas amarelas.
- Pastas, discos e Este Computador têm desenhos do próprio projeto, usados quando não há imagem do usuário.
- Fora a troca de todas as pastas, só são alterados arquivos e chaves do usuário atual. Arquivos `.exe`, arquivos do sistema e atalhos de todos os usuários ficam como estão.
- Antes de cada troca, o atalho inteiro é copiado, e os valores do registro são anotados. Desligar cada opção devolve o que ela mudou.
- Se o ícone foi mudado por fora, a escolha nova passa a ser a original.
- O nome do `.ico` inclui o conteúdo da imagem, porque o Windows guarda ícones pelo caminho.
- A troca é refeita por aviso: opção, tema, pasta `icons` e pastas de atalhos.

## Consequências

- Os ícones continuam trocados com o programa fechado, mas só acompanham o tema com ele aberto.
- Antes de remover o programa, é preciso desligar as opções.
- A troca de todas as pastas vale para todas as contas do computador e não acompanha o tema.
- As pastas deixam de mostrar uma prévia do que têm dentro, só na conta de quem ligou a opção.
- Trocar a Lixeira ou os discos faz o Windows redesenhar os ícones da área de trabalho.
- Os `.ico` antigos não são apagados, pois cópias de atalhos podem usá-los. Cada um tem cerca de 400 KB.
