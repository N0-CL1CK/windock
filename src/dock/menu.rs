//! Menu do botão direito, com o visual dos painéis. Só mostra e devolve a escolha; quem executa é
//! a dock.

use crate::ui::{Rect, Style, Ui, View};
use windows::Win32::{
    Foundation::HWND,
    UI::Input::KeyboardAndMouse::{VK_DOWN, VK_RETURN, VK_UP},
};

/// Janelas listadas, das mais recentes. Mais que isso não caberia na tela.
const MAX_WINDOWS: usize = 20;

const PAD: f32 = 6.0;
const ROW: f32 = 24.0;
const SEPARATOR: f32 = 9.0;
/// Espaço da marca de seleção, antes do texto.
const CHECK: f32 = 26.0;
const END: f32 = 14.0;
const MIN_WIDTH: f32 = 170.0;
const MAX_WIDTH: f32 = 340.0;
pub const TEXT_SIZE: f32 = 13.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Choice {
    Focus(HWND),
    Launch,
    TogglePin,
    CloseWindows,
    EmptyTrash,
    ToggleTaskbar,
    Settings,
    Quit,
}

pub struct Entry {
    pub hwnd: HWND,
    pub title: String,
    pub active: bool,
}

pub struct Menu {
    /// `None` quando o clique não foi sobre um app.
    pub item: Option<ItemMenu>,
    /// Barra de tarefas visível no momento; `None` se a dock não a substitui.
    pub taskbar_visible: Option<bool>,
}

pub struct ItemMenu {
    pub windows: Vec<Entry>,
    /// Se está fixado; `None` se isso não pode mudar.
    pub pinned: Option<bool>,
    /// Só na Lixeira: se há algo nela.
    pub trash_full: Option<bool>,
}

#[derive(Debug, PartialEq)]
pub struct Row {
    text: String,
    choice: Choice,
    checked: bool,
    enabled: bool,
}

/// `None` é um separador.
pub type Rows = Vec<Option<Row>>;

pub fn rows(menu: Menu) -> Rows {
    let row = |choice, text: &str, checked| Some(Row { text: text.into(), choice, checked, enabled: true });
    let mut rows = Vec::new();
    if let Some(item) = menu.item {
        let count = item.windows.len();
        for window in item.windows.into_iter().take(MAX_WINDOWS) {
            rows.push(row(Choice::Focus(window.hwnd), &window.title, window.active));
        }
        if count > 0 {
            rows.push(None);
        }
        rows.push(row(Choice::Launch, if count == 0 { "Abrir" } else { "Nova janela" }, false));
        if let Some(pinned) = item.pinned {
            rows.push(row(Choice::TogglePin, "Manter na dock", pinned));
        }
        match count {
            0 => {}
            1 => rows.push(row(Choice::CloseWindows, "Fechar janela", false)),
            n => rows.push(row(Choice::CloseWindows, &format!("Fechar {n} janelas"), false)),
        }
        if let Some(enabled) = item.trash_full {
            let text = "Esvaziar Lixeira...".into();
            rows.push(Some(Row { text, choice: Choice::EmptyTrash, checked: false, enabled }));
        }
        rows.push(None);
    }
    if let Some(visible) = menu.taskbar_visible {
        rows.push(row(Choice::ToggleTaskbar, "Mostrar barra do Windows", visible));
    }
    rows.push(row(Choice::Settings, "Configurações...", false));
    rows.push(row(Choice::Quit, "Encerrar dock", false));
    rows
}

/// Largura e altura do menu. `measure` informa a largura de um texto.
pub fn size(rows: &Rows, measure: impl Fn(&str) -> f32) -> (f32, f32) {
    let text = rows.iter().flatten().map(|row| measure(&row.text)).fold(0.0, f32::max);
    let height: f32 = rows.iter().map(|row| if row.is_some() { ROW } else { SEPARATOR }).sum();
    ((2.0 * PAD + CHECK + text + END).ceil().clamp(MIN_WIDTH, MAX_WIDTH), height + 2.0 * PAD)
}

pub struct MenuView {
    pub rows: Rows,
    /// Item da dock ao qual o menu se refere.
    pub key: String,
    /// Linha realçada pelo mouse ou pelo teclado.
    selected: Option<usize>,
    cursor: Option<(f32, f32)>,
}

impl MenuView {
    pub fn new(rows: Rows, key: String) -> Self {
        Self { rows, key, selected: None, cursor: None }
    }

    fn enabled(&self, index: usize) -> bool {
        self.rows[index].as_ref().is_some_and(|row| row.enabled)
    }

    /// Próxima linha que pode ser escolhida, dando a volta no fim.
    fn step(&self, forward: bool) -> Option<usize> {
        let count = self.rows.len();
        let start = self.selected.unwrap_or(if forward { count - 1 } else { 0 });
        (1..=count)
            .map(|by| if forward { start + by } else { start + count - by } % count)
            .find(|&index| self.enabled(index))
    }

    fn draw(&mut self, ui: &mut Ui<'_>) -> Option<Choice> {
        let mut chosen = None;
        match ui.key() {
            Some(key) if key == VK_DOWN.0 => self.selected = self.step(true),
            Some(key) if key == VK_UP.0 => self.selected = self.step(false),
            Some(key) if key == VK_RETURN.0 => chosen = self.selected,
            _ => {}
        }
        // Com o mouse parado, vale o que o teclado escolheu.
        let moved = std::mem::replace(&mut self.cursor, ui.cursor()) != ui.cursor();
        if moved {
            self.selected = None;
        }
        let mut y = PAD;
        for index in 0..self.rows.len() {
            let Some(row) = &self.rows[index] else {
                ui.separator(PAD + 10.0, y + 4.0, ui.width() - 2.0 * PAD - 20.0);
                y += SEPARATOR;
                continue;
            };
            let area = Rect::new(PAD, y, ui.width() - 2.0 * PAD, ROW);
            y += ROW;
            if row.enabled {
                if moved && ui.hovered(area) {
                    self.selected = Some(index);
                }
                if ui.clicked(area) {
                    chosen = Some(index);
                }
            }
            let selected = self.selected == Some(index);
            if selected {
                ui.fill(area, 5.0, ui.theme.accent);
            }
            let color = match () {
                _ if selected => ui.theme.on_accent,
                _ if row.enabled => ui.theme.text,
                _ => ui.theme.text_dim,
            };
            if row.checked {
                ui.glyph(Rect { w: CHECK, ..area }, '\u{E73E}', 11.0, color);
            }
            let text = Rect::new(area.x + CHECK, area.y, area.w - CHECK - END + PAD, area.h);
            ui.text(text, &row.text, Style { color, ..ui.style(TEXT_SIZE) });
        }
        ui.set_height(y + PAD);
        chosen.and_then(|index| Some(self.rows[index].as_ref()?.choice))
    }
}

impl View for MenuView {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if let Some(choice) = self.draw(ui) {
            super::menu_chosen(choice, &self.key);
        }
    }

    fn closed(&mut self, hwnd: HWND) {
        super::menu_closed(hwnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{Input, snapshot};

    fn window(title: &str, active: bool) -> Entry {
        Entry { hwnd: HWND::default(), title: title.into(), active }
    }

    fn menu(windows: Vec<Entry>, pinned: Option<bool>, trash_full: Option<bool>) -> Rows {
        let item = Some(ItemMenu { windows, pinned, trash_full });
        rows(Menu { item, taskbar_visible: Some(false) })
    }

    fn texts(rows: &Rows) -> Vec<&str> {
        rows.iter().map(|row| row.as_ref().map_or("-", |row| &row.text)).collect()
    }

    #[test]
    fn rows_depend_on_the_item() {
        let app = menu(vec![window("A & B", true), window("C", false)], Some(true), None);
        let general = ["-", "Mostrar barra do Windows", "Configurações...", "Encerrar dock"];
        let own = ["A & B", "C", "-", "Nova janela", "Manter na dock", "Fechar 2 janelas"];
        assert_eq!(texts(&app), [&own[..], &general[..]].concat());
        assert!(app[4].as_ref().unwrap().checked);

        let trash = menu(vec![], None, Some(false));
        assert_eq!(texts(&trash), [&["Abrir", "Esvaziar Lixeira..."], &general[..]].concat());
        assert!(!trash[1].as_ref().unwrap().enabled);

        let empty = rows(Menu { item: None, taskbar_visible: None });
        assert_eq!(texts(&empty), ["Configurações...", "Encerrar dock"]);
    }

    #[test]
    fn keyboard_skips_separators_and_disabled_rows() {
        let mut view = MenuView::new(menu(vec![], None, Some(false)), String::new());
        let mut visited = Vec::new();
        for _ in 0..5 {
            view.selected = view.step(true);
            visited.push(view.selected.unwrap());
        }
        assert_eq!(visited, [0, 3, 4, 5, 0]);
        view.selected = view.step(false);
        assert_eq!(view.selected, Some(5));
    }

    struct Recorder(MenuView, Vec<Choice>);

    impl View for Recorder {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.1.extend(self.0.draw(ui));
        }
    }

    /// Grava `target/snapshots/menu-*.png` para conferência visual.
    #[test]
    fn screens() {
        let folder = std::path::Path::new("target/snapshots");
        std::fs::create_dir_all(folder).unwrap();
        let long = "Um documento com um título comprido demais para caber na largura do menu";
        for (theme, dark) in [("dark", true), ("light", false)] {
            let app = menu(vec![window(long, false), window("Outra janela", true)], Some(true), None);
            let (width, height) = size(&app, |text| text.len() as f32 * 7.0);
            assert_eq!(width, MAX_WIDTH);
            let mut view = Recorder(MenuView::new(app, String::new()), Vec::new());
            let key = |key: u16| Input { key: Some(key), ..Default::default() };
            // Seta duas vezes e Enter: a segunda janela.
            let keys = [key(VK_DOWN.0), key(VK_DOWN.0), key(VK_RETURN.0)];
            let path = folder.join(format!("menu-app-{theme}.png"));
            assert_eq!(snapshot(&mut view, (width, height), dark, &keys, &path), height);
            assert_eq!(view.1, [Choice::Focus(HWND::default())]);

            let trash = menu(vec![], None, Some(false));
            let (width, height) = size(&trash, |text| text.len() as f32 * 7.0);
            let mut view = Recorder(MenuView::new(trash, String::new()), Vec::new());
            let click = |y: f32| {
                let at = Some((60.0, y));
                Input { cursor: at, press: at, released: true, ..Default::default() }
            };
            // A linha apagada não responde; a primeira, sim.
            let path = folder.join(format!("menu-lixeira-{theme}.png"));
            snapshot(&mut view, (width, height), dark, &[click(42.0), click(18.0)], &path);
            assert_eq!(view.1, [Choice::Launch]);
        }
    }
}
