//! Lado esquerdo da barra: menu do sistema e app ativo.

use crate::{
    platform::{shell, windows as apps},
    popover::{self, Panel},
    ui::{Rect, Style, Ui},
};
use std::{cell::RefCell, collections::HashMap};

#[derive(Default)]
struct Active {
    name: String,
    /// Nomes por identidade: `shell::display_name` é lento demais para cada quadro.
    names: HashMap<String, String>,
}

thread_local! {
    static ACTIVE: RefCell<Active> = RefCell::default();
}

#[derive(Default)]
pub struct Left {
    /// O app que já estava ativo quando o programa abriu não gera aviso.
    started: bool,
}

impl Left {
    pub fn ui(&mut self, ui: &mut Ui<'_>, bar: usize) {
        if !std::mem::replace(&mut self.started, true) {
            active_changed();
        }
        let name = ACTIVE.with_borrow(|active| active.name.clone());
        if let Some(center) = draw(ui, &name, popover::open_on(bar) == Some(Panel::System)) {
            super::toggle_panel(bar, Panel::System, center * ui.scale());
        }
    }
}

/// Devolve o centro do botão do menu quando ele é clicado.
pub(super) fn draw(ui: &mut Ui<'_>, name: &str, menu_open: bool) -> Option<f32> {
    let menu = Rect::new(8.0, 3.0, 33.0, ui.height() - 6.0);
    if menu_open {
        ui.fill(menu, 5.0, ui.theme.hover);
    }
    let clicked = ui.hot(menu, 5.0);
    super::label::name(ui, menu, "Menu do sistema");
    // Quatro quadrados: o símbolo do Windows, desenhado porque a fonte de símbolos não o tem.
    let (left, top) = (menu.x + 10.0, ((ui.height() - 13.0) / 2.0).floor());
    for (column, row) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
        ui.fill(Rect::new(left + 7.0 * column, top + 7.0 * row, 6.0, 6.0), 1.0, ui.theme.text);
    }
    let style = Style { weight: 600, ..ui.style(13.0) };
    ui.text(Rect::new(menu.right() + 8.0, 0.0, 240.0, ui.height()), name, style);
    clicked.then_some(menu.x + menu.w / 2.0)
}

/// A janela ativa mudou. Chamada antes de redesenhar a barra.
pub fn active_changed() {
    // Menus, barras do Windows e janelas do próprio programa mantêm o nome atual.
    let Some(app) = apps::active() else { return };
    // Sem manter o empréstimo: consultar o nome pode processar mensagens e voltar para cá.
    let cached = ACTIVE.with_borrow(|active| active.names.get(&app.key).cloned());
    let name = cached.unwrap_or_else(|| shell::display_name(&app.target));
    ACTIVE.with_borrow_mut(|active| {
        active.names.insert(app.key, name.clone());
        active.name = name;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Só lê: `cargo test -- --ignored --nocapture real_active_app`.
    #[test]
    #[ignore]
    fn real_active_app() {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        active_changed();
        ACTIVE.with_borrow(|active| println!("app ativo: {:?} {:?}", active.name, active.names));
        for (_, app) in apps::list() {
            println!("{} -> {}", app.key, shell::display_name(&app.target));
        }
        println!("área de trabalho -> {}", shell::display_name(&shell::explorer_path()));
    }
}
