//! Painel: Sistema.

use crate::{
    platform::{
        power::{self, Action},
        shell,
    },
    ui::{Align, Rect, Style, Ui, View},
};

pub const WIDTH: f32 = 240.0;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Choice {
    OwnSettings,
    Settings,
    TaskManager,
    Sleep,
    Restart,
    ShutDown,
    Lock,
    SignOut,
    ToggleTaskbar,
    Quit,
}

/// `None` é um separador.
const ENTRIES: [Option<(&str, Choice)>; 14] = [
    Some(("Configurações da dock e da barra", Choice::OwnSettings)),
    None,
    Some(("Configurações do Windows", Choice::Settings)),
    Some(("Gerenciador de Tarefas", Choice::TaskManager)),
    None,
    Some(("Suspender", Choice::Sleep)),
    Some(("Reiniciar...", Choice::Restart)),
    Some(("Desligar...", Choice::ShutDown)),
    None,
    Some(("Bloquear tela", Choice::Lock)),
    Some(("Sair da conta...", Choice::SignOut)),
    None,
    Some(("Mostrar barra do Windows", Choice::ToggleTaskbar)),
    Some(("Encerrar", Choice::Quit)),
];

/// Pergunta e texto do botão das ações que pedem confirmação.
fn confirmation(choice: Choice) -> Option<(&'static str, &'static str)> {
    match choice {
        Choice::Restart => Some(("Reiniciar o computador?", "Reiniciar")),
        Choice::ShutDown => Some(("Desligar o computador?", "Desligar")),
        Choice::SignOut => Some(("Sair da conta?", "Sair")),
        _ => None,
    }
}

#[derive(Default)]
pub struct SystemMenu {
    /// Ação aguardando confirmação.
    confirming: Option<Choice>,
}

impl SystemMenu {
    /// Devolve a ação escolhida. Nada é executado aqui, para os testes poderem clicar.
    fn draw(&mut self, ui: &mut Ui<'_>) -> Option<Choice> {
        match self.confirming {
            Some(choice) => self.question(ui, choice),
            None => self.menu(ui),
        }
    }

    fn menu(&mut self, ui: &mut Ui<'_>) -> Option<Choice> {
        let mut chosen = None;
        let mut y = 6.0;
        for entry in ENTRIES {
            let Some((text, choice)) = entry else {
                ui.separator(16.0, y + 4.0, WIDTH - 32.0);
                y += 9.0;
                continue;
            };
            if ui.menu_item(Rect::new(6.0, y, WIDTH - 12.0, 24.0), text) {
                if confirmation(choice).is_some() {
                    self.confirming = Some(choice);
                } else {
                    chosen = Some(choice);
                }
            }
            y += 24.0;
        }
        ui.set_height(y + 6.0);
        chosen
    }

    /// Os botões ficam acima de onde estavam os itens, para um clique duplo não confirmar.
    fn question(&mut self, ui: &mut Ui<'_>, choice: Choice) -> Option<Choice> {
        let (question, action) = confirmation(choice)?;
        let title = Style { weight: 600, align: Align::Center, ..ui.style(13.0) };
        ui.text(Rect::new(10.0, 10.0, WIDTH - 20.0, 20.0), question, title);
        let detail = Style { align: Align::Center, color: ui.theme.text_dim, ..ui.style(11.0) };
        ui.text(Rect::new(10.0, 30.0, WIDTH - 20.0, 18.0), "Os apps poderão pedir para salvar.", detail);

        let width = (WIDTH - 36.0) / 2.0;
        if ui.button(Rect::new(14.0, 58.0, width, 26.0), "Cancelar") {
            // Fecha em vez de voltar ao menu: um clique duplo acertaria "Suspender".
            crate::popover::close();
        }
        let area = Rect::new(22.0 + width, 58.0, width, 26.0);
        ui.fill(area, 6.0, ui.theme.accent);
        let clicked = ui.hot(area, 6.0);
        let label = Style { align: Align::Center, color: ui.theme.on_accent, ..ui.style(13.0) };
        ui.text(area, action, label);
        ui.set_height(96.0);
        clicked.then_some(choice)
    }
}

impl View for SystemMenu {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if let Some(choice) = self.draw(ui) {
            crate::popover::close();
            run(choice);
        }
    }
}

fn run(choice: Choice) {
    match choice {
        Choice::OwnSettings => crate::settings::open(),
        Choice::Settings => shell::launch("ms-settings:"),
        Choice::TaskManager => shell::launch("taskmgr"),
        Choice::Sleep => power::perform(Action::Sleep),
        Choice::Restart => power::perform(Action::Restart),
        Choice::ShutDown => power::perform(Action::ShutDown),
        Choice::Lock => power::perform(Action::Lock),
        Choice::SignOut => power::perform(Action::SignOut),
        Choice::ToggleTaskbar => crate::dock::toggle_taskbar(),
        Choice::Quit => crate::dock::quit(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{Input, snapshot};

    /// Usa só o desenho: nenhuma escolha é executada.
    #[derive(Default)]
    struct Recorder {
        menu: SystemMenu,
        chosen: Vec<Choice>,
    }

    impl View for Recorder {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.chosen.extend(self.menu.draw(ui));
        }
    }

    fn click(x: f32, y: f32) -> Input {
        Input { cursor: Some((x, y)), press: Some((x, y)), released: true, ..Default::default() }
    }

    /// Grava `target/snapshots/system-*.png` para conferência visual.
    #[test]
    fn screens() {
        let folder = std::path::Path::new("target/snapshots");
        std::fs::create_dir_all(folder).unwrap();
        for dark in [true, false] {
            let theme = if dark { "dark" } else { "light" };
            let mut view = Recorder::default();
            let hover = Input { cursor: Some((60.0, 18.0)), ..Default::default() };
            let path = folder.join(format!("system-{theme}.png"));
            assert_eq!(snapshot(&mut view, (WIDTH, 288.0), dark, &[hover], &path), 288.0);

            // "Desligar..." só pergunta.
            let path = folder.join(format!("system-confirm-{theme}.png"));
            assert_eq!(snapshot(&mut view, (WIDTH, 96.0), dark, &[click(60.0, 156.0)], &path), 96.0);
            assert_eq!(view.menu.confirming, Some(Choice::ShutDown));
            assert!(view.chosen.is_empty());

            // Cancelar não escolhe nada; confirmar entrega a ação uma única vez.
            let path = folder.join("system-after.png");
            snapshot(&mut view, (WIDTH, 96.0), dark, &[click(60.0, 71.0)], &path);
            assert!(view.chosen.is_empty());
            let mut view = Recorder::default();
            snapshot(&mut view, (WIDTH, 288.0), dark, &[click(60.0, 132.0), click(170.0, 71.0)], &path);
            assert_eq!(view.chosen, [Choice::Restart]);
            std::fs::remove_file(path).unwrap();
        }
    }
}
