# Módulo icons

Ícones da pasta `icons` do usuário: na dock e, se a opção estiver ligada, no Windows (ADR 0014).

- `custom.rs`: acha e lê as imagens, que têm preferência sobre os ícones do Windows. Nunca inclua no projeto ícones de terceiros sem conferir a licença.
- `ico.rs`: monta o `.ico`. Só matemática; toda mudança aqui precisa de teste.
- `all_folders.rs`: todas as pastas comuns de uma vez, por `Shell Icons` no registro do computador. Não depende da opção dos outros ícones nem do serviço.
- `folders.rs`: só desfaz os `desktop.ini` que uma versão anterior pôs nas pastas da área de trabalho.
- `builtin.rs`: desenhos do projeto para pastas, discos e Este Computador. São feitos por `assets/icons/desenhar.py`; edite o script, não os PNG.
- `originals.rs`: o que havia antes da troca.
- `mod.rs`: serviço em uma thread própria, que aplica e desfaz. O acesso ao Windows fica em `platform/shell_icons.rs`.

Regras:

- Grave o original antes de trocar um ícone. Se `originals.toml` não puder ser lido, não mude nada.
- `Target::update` repetido sem novidades não grava nada: cada gravação gera um aviso, e viraria um ciclo.
- Nunca crie arquivos dentro das pastas do usuário, nem troque o ícone que outro programa pôs em uma pasta ou disco.
- O Windows prefere a prévia guardada ao ícone da pasta: a troca de todas desliga as prévias e apaga as miniaturas.
- Só a troca de todas as pastas exige administrador, e só depois de um clique do usuário. O processo elevado grava aqueles valores e termina.
- O ícone de todas as pastas fica em `ProgramData`: outras contas não leem a pasta do usuário.
- Mudou o que `ico.rs` gera, mude também o nome dos arquivos: os existentes não são refeitos.
- Testes usam pastas temporárias e uma chave própria do registro, nunca os atalhos reais.
