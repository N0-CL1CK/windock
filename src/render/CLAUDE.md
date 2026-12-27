# Módulo render

Cria os dispositivos gráficos e a superfície transparente. Não conhece a dock.

- As coordenadas são pixels físicos; quem chama aplica a escala do monitor.
- Todas as superfícies dividem um dispositivo (`Gpu`). Solte as superfícies e chame `shutdown` antes do fim da thread: liberá-las depois derruba o programa.
- Os bitmaps pertencem ao dispositivo. Se ele for perdido, recrie `Surface` e recarregue os ícones.
- Texto sem `Style::font` usa a fonte da interface, escolhida em `fonts.rs`. Nunca inclua arquivos de fonte no projeto sem conferir a licença.
