# 0001: Rust nativo com o crate `windows`

Status: Aceito (2026-12-26)

## Contexto

O programa fica aberto o dia todo. C# com WPF daria menos trabalho na interface. Tauri depende do WebView2.

## Decisão

Rust nativo, chamando Win32, Direct2D e DirectComposition pelo crate `windows`.

## Consequências

- Menor uso de memória e nenhum runtime para instalar.
- Componentes visuais (menus, controles deslizantes, calendário) são escritos por nós.
