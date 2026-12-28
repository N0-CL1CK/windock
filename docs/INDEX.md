# Índice da documentação

| Preciso de... | Arquivo |
|---|---|
| O que funciona, o que falta e o próximo passo | [STATE.md](STATE.md) |
| Campos do arquivo de configuração | [CONFIG.md](CONFIG.md) |
| Regras da dock (layout, itens, cliques) | [../src/dock/CLAUDE.md](../src/dock/CLAUDE.md) |
| Regras dos ícones próprios, na dock e no Windows | [../src/icons/CLAUDE.md](../src/icons/CLAUDE.md) |
| Regras da integração com o Windows | [../src/platform/CLAUDE.md](../src/platform/CLAUDE.md) |
| Regras da barra superior | [../src/bar/CLAUDE.md](../src/bar/CLAUDE.md) |
| Regras da ilha dinâmica | [../src/island/CLAUDE.md](../src/island/CLAUDE.md) |
| Regras dos painéis | [../src/popover/CLAUDE.md](../src/popover/CLAUDE.md) |
| Regras do efeito ao minimizar | [../src/lamp/CLAUDE.md](../src/lamp/CLAUDE.md) |
| Regras da janela de configurações | [../src/settings/CLAUDE.md](../src/settings/CLAUDE.md) |
| Regras do kit de interface | [../src/ui/CLAUDE.md](../src/ui/CLAUDE.md) |
| Regras do desenho na GPU | [../src/render/CLAUDE.md](../src/render/CLAUDE.md) |

## Decisões (ADRs)

| ADR | Decisão | Status |
|---|---|---|
| [0001](adr/0001-rust-nativo.md) | Rust nativo com o crate `windows` | Aceito |
| [0002](adr/0002-documentacao.md) | Organização da documentação | Aceito |
| [0003](adr/0003-composicao-e-janela-de-entrada.md) | Desenho por DirectComposition e janela de entrada separada | Proposto |
| [0004](adr/0004-dois-processos.md) | Dock e configurações em processos separados | Proposto |
| [0005](adr/0005-substituir-a-barra-de-tarefas.md) | Substituir a barra de tarefas com um guardião | Proposto |
| [0006](adr/0006-apps-fixados.md) | Apps fixados em arquivo próprio | Proposto |
| [0007](adr/0007-barra-paineis-e-servicos.md) | Barra, painéis e serviços no mesmo processo | Proposto |
| [0008](adr/0008-bandeja-pela-memoria-do-explorer.md) | Bandeja lida do Explorer | Proposto |
| [0009](adr/0009-janela-de-configuracoes.md) | Janela de configurações no mesmo executável | Proposto |
| [0010](adr/0010-magic-lamp.md) | Magic lamp com a miniatura do Windows | Proposto |
| [0011](adr/0011-ilha-dinamica.md) | Ilha dinâmica em janela própria sobre a barra | Proposto |
| [0012](adr/0012-barra-em-cada-monitor.md) | Uma barra completa em cada monitor | Proposto |
| [0013](adr/0013-avisos-do-windows-invisiveis.md) | Avisos do Windows invisíveis, mas vivos | Proposto |
| [0014](adr/0014-icones-proprios-no-windows.md) | Ícones próprios nos atalhos, nas pastas e na Lixeira | Proposto |
