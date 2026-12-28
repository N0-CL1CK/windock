# Arquivo de configuração

Local: `%APPDATA%\macos-gui\config.toml`. A variável `MACOS_GUI_CONFIG` aponta para outro arquivo.

A dock só lê; quem grava é a janela de configurações, que muda apenas os campos alterados e não preserva comentários. O arquivo é opcional, assim como cada campo. Mudanças valem na hora; um arquivo inválido é ignorado e os valores atuais continuam.

```toml
[dock]
icon_size = 56        # tamanho do ícone em repouso, 24 a 128
magnification = true  # ampliar ao passar o mouse
magnified_size = 100  # tamanho máximo ampliado, até 200
opacity = 0.5         # opacidade do fundo, 0 a 1
bottom_margin = 6     # distância até a borda inferior, 0 a 64
show_labels = true    # nome do app acima do ícone
auto_hide = false     # esconder a dock; encostar na borda inferior a traz de volta
reserve_space = true  # janelas maximizadas terminam acima da dock (sem efeito com auto_hide)
replace_taskbar = true # esconder a barra de tarefas do Windows
minimize_effect = true # efeito magic lamp ao minimizar e ao restaurar pela dock

[bar]
enabled = true        # barra superior
opacity = 0.7         # opacidade do fundo, 0 a 1
show_date = true      # data ao lado da hora
show_seconds = false  # segundos no relógio
island = true         # ilha dinâmica no centro da barra; esconde os avisos do Windows

[appearance]
font = "Segoe UI"     # fonte da interface
windows_icons = false # usar os ícones próprios nos atalhos, nas pastas do usuário, nos discos e na Lixeira; desligar desfaz
```

A fonte é procurada na pasta `fonts`, ao lado deste arquivo, e depois entre as do Windows. Se não existir, vale a Segoe UI. Um arquivo novo na pasta só é visto ao trocar de fonte ou ao reabrir o programa. Famílias separadas para textos e títulos, como `SF Pro Text` e `SF Pro Display`, são escolhidas pelo tamanho: use `SF Pro`.

Ícones próprios da dock ficam na pasta `icons`, também ao lado deste arquivo, em PNG, ICO ou ICNS. O nome do arquivo é o nome que a dock mostra (`Brave.png`) ou o do programa (`brave.png`). A Lixeira usa `Lixeira` e, se houver, `Lixeira cheia`. Com ` light` ou ` dark` no fim (`Brave dark.png`), o ícone vale só para aquele tema do Windows. A margem vazia é cortada, e a dock atualiza na hora.

Com `windows_icons`, os mesmos arquivos valem para os atalhos de programas da área de trabalho (fora de subpastas) e do Menu Iniciar do usuário, e para a Lixeira. O atalho usa a imagem com o nome dele ou com o do programa; se ele abre o programa com argumentos, só o nome do atalho conta.

Também mudam as pastas do usuário (`Downloads`, `Documentos`, `Imagens`, `Músicas`, `Vídeos`, `Área de Trabalho`, `Objetos 3D`), os discos fixos (`Disco`) e `Este Computador`. Para esses, o programa tem desenhos próprios; uma imagem sua com o mesmo nome vale mais. Discos com ícone de outro programa ficam como estão.

As pastas comuns têm uma opção à parte, "Trocar o ícone de todas as pastas", que não fica neste arquivo: o Windows guarda essa troca no registro do computador. Ela pede administrador, vale para todas as contas, reinicia o Explorador e usa a imagem `Pasta`. Para aplicar uma imagem nova ou a do outro tema, desligue e ligue de novo.

A pasta `windows-icons`, ao lado deste arquivo, guarda os `.ico` gerados e os originais: não a apague com a opção ligada.

A lista de apps fixados fica em `pins.toml`, na mesma pasta. Só a dock grava esse arquivo.

Tamanhos em pixels a 100% de escala. Padrões e limites reais: [src/config.rs](../src/config.rs).
