//! Itens da dock: apps fixados, apps abertos e Lixeira.

use super::{
    layout::Slot,
    pins::{self, Pin},
};
use crate::{
    icons::custom,
    platform::{appearance, shell, trash, windows::AppIdentity},
    render::{Label, Surface},
};
use std::{path::Path, time::Instant};
use windows::Win32::{Foundation::HWND, Graphics::Direct2D::ID2D1Bitmap1};

const ICON_PIXELS: i32 = 256;
const BOUNCE_SECONDS: f32 = 0.62;
const MAX_BOUNCES: u32 = 14;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Pinned,
    Running,
    Separator,
    Trash,
}

struct Bounce {
    started: Instant,
    /// Quantos pulos completos dar. Diminui quando o app abre.
    limit: u32,
}

pub struct Item {
    pub kind: Kind,
    pub name: String,
    pub key: String,
    /// O que abrir.
    pub target: String,
    /// De onde tirar o ícone.
    icon_source: String,
    pub windows: Vec<HWND>,
    pub icon: Option<ID2D1Bitmap1>,
    pub label: Option<Label>,
    pub presence: f32,
    /// Distância até a posição final, em pixels. Anima a troca de lugar.
    pub shift: f32,
    leaving: bool,
    bounce: Option<Bounce>,
}

impl Item {
    pub fn new(kind: Kind, name: String, key: String, target: String) -> Self {
        Self {
            kind,
            name,
            key,
            icon_source: target.clone(),
            target,
            windows: Vec::new(),
            icon: None,
            label: None,
            presence: 1.0,
            shift: 0.0,
            leaving: false,
            bounce: None,
        }
    }

    fn running(identity: AppIdentity) -> Self {
        let name = shell::display_name(&identity.target);
        Self {
            presence: 0.0,
            icon_source: identity.icon,
            ..Self::new(Kind::Running, name, identity.key, identity.target)
        }
    }

    pub fn load_graphics(&mut self, surface: &Surface, label_size: f32) {
        if self.kind == Kind::Separator {
            return;
        }
        // O caminho do ícone pode mudar quando o app se atualiza.
        self.icon = custom::icon(&self.icon_names(), appearance::state().dark)
            .or_else(|| shell::icon(&self.icon_source, ICON_PIXELS))
            .or_else(|| shell::icon(&self.target, ICON_PIXELS))
            .and_then(|pixels| surface.bitmap(&pixels).ok());
        self.label = surface.label(&self.name, label_size).ok();
    }

    /// Nomes de arquivo aceitos na pasta de ícones, por preferência.
    fn icon_names(&self) -> Vec<&str> {
        let program = |path| Path::new(path).file_stem().and_then(|stem| stem.to_str()).unwrap_or_default();
        match self.kind {
            Kind::Trash if trash::is_full() => vec!["Lixeira cheia", "Lixeira"],
            Kind::Trash => vec!["Lixeira"],
            _ => vec![&self.name, program(&self.key), program(&self.icon_source)],
        }
    }

    fn from_pin(pin: Pin) -> Self {
        Self { icon_source: pin.icon, ..Self::new(Kind::Pinned, pin.name, pin.key, pin.target) }
    }

    pub fn to_pin(&self) -> Pin {
        Pin {
            name: self.name.clone(),
            key: self.key.clone(),
            target: self.target.clone(),
            icon: self.icon_source.clone(),
        }
    }

    pub fn is_app(&self) -> bool {
        matches!(self.kind, Kind::Pinned | Kind::Running)
    }

    pub fn is_bouncing(&self) -> bool {
        self.bounce.is_some()
    }

    /// Fixa ou solta o app. Um app solto e sem janelas sai da dock.
    pub fn toggle_pin(&mut self) {
        self.kind = if self.kind == Kind::Pinned { Kind::Running } else { Kind::Pinned };
        self.leaving = self.kind == Kind::Running && self.windows.is_empty();
    }

    pub fn slot(&self) -> Slot {
        match self.kind {
            Kind::Separator => Slot::Separator,
            // Suaviza o começo e o fim da entrada.
            _ => Slot::Icon { presence: self.presence * self.presence * (3.0 - 2.0 * self.presence) },
        }
    }

    pub fn start_bounce(&mut self) {
        if self.bounce.is_none() {
            self.bounce = Some(Bounce { started: Instant::now(), limit: MAX_BOUNCES });
        }
    }

    /// Altura do pulo, de 0 a 1.
    pub fn bounce_height(&self) -> f32 {
        self.bounce.as_ref().map_or(0.0, |bounce| {
            let phase = (bounce.started.elapsed().as_secs_f32() / BOUNCE_SECONDS).fract();
            4.0 * phase * (1.0 - phase)
        })
    }

    fn set_windows(&mut self, windows: Vec<HWND>) {
        if let Some(bounce) = &mut self.bounce
            && !windows.is_empty()
        {
            // Termina o pulo atual em vez de cair de repente.
            let current = (bounce.started.elapsed().as_secs_f32() / BOUNCE_SECONDS) as u32 + 1;
            bounce.limit = bounce.limit.min(current);
        }
        self.leaving = self.kind == Kind::Running && windows.is_empty();
        self.windows = windows;
    }

    /// Avança as animações do item e informa se ainda há movimento.
    fn advance(&mut self, dt: f32) -> bool {
        if let Some(bounce) = &self.bounce
            && bounce.started.elapsed().as_secs_f32() >= bounce.limit as f32 * BOUNCE_SECONDS
        {
            self.bounce = None;
        }
        let target = if self.leaving { 0.0 } else { 1.0 };
        let step = dt * 5.0;
        self.presence += (target - self.presence).clamp(-step, step);
        self.shift *= (-dt * 14.0).exp();
        if self.shift.abs() < 0.5 {
            self.shift = 0.0;
        }
        self.bounce.is_some() || self.presence != target || self.shift != 0.0
    }
}

pub fn initial() -> Vec<Item> {
    let explorer = AppIdentity::from_exe(&shell::explorer_path());
    let mut items: Vec<Item> = Vec::new();
    // Na primeira vez, aproveita o que já está fixado na barra do Windows.
    let pins = pins::load().unwrap_or_else(|| {
        let from_shortcut = |s: shell::Shortcut| Pin {
            name: s.name,
            key: s.identity.key,
            icon: s.path.clone(),
            target: s.path,
        };
        shell::pinned().into_iter().map(from_shortcut).collect()
    });
    for pin in pins {
        // Dois atalhos para o mesmo app dividiriam as mesmas janelas.
        if items.iter().any(|item| item.key == pin.key) {
            continue;
        }
        let mut item = Item::from_pin(pin);
        if item.key == explorer.key {
            item.target = explorer.target.clone();
            item.icon_source = explorer.icon.clone();
        }
        items.push(item);
    }
    // O Explorador ocupa o lugar do Finder: sempre o primeiro.
    match items.iter().position(|item| item.key == explorer.key) {
        Some(index) => items[..=index].rotate_right(1),
        None => {
            let name = shell::display_name(&explorer.target);
            items.insert(0, Item::new(Kind::Pinned, name, explorer.key, explorer.target));
        }
    }
    items.push(Item::new(Kind::Separator, String::new(), String::new(), String::new()));
    let name = shell::display_name(shell::TRASH_ICON);
    let mut trash = Item::new(Kind::Trash, name, shell::TRASH_FOLDER.into(), shell::TRASH_FOLDER.into());
    trash.icon_source = shell::TRASH_ICON.into();
    items.push(trash);
    items
}

/// Atualiza os itens com as janelas abertas. Apps novos entram antes do separador.
pub fn sync(items: &mut Vec<Item>, windows: Vec<(HWND, AppIdentity)>) {
    let mut groups: Vec<(AppIdentity, Vec<HWND>)> = Vec::new();
    for (hwnd, identity) in windows {
        match groups.iter_mut().find(|(known, _)| known.key == identity.key) {
            Some((_, list)) => list.push(hwnd),
            None => groups.push((identity, vec![hwnd])),
        }
    }
    for item in items.iter_mut().filter(|item| item.is_app()) {
        let found = groups.iter().position(|(identity, _)| identity.key == item.key);
        item.set_windows(found.map(|i| groups.swap_remove(i).1).unwrap_or_default());
    }
    for (identity, list) in groups {
        let end = items.iter().position(|i| i.kind == Kind::Separator).unwrap_or(items.len());
        let mut item = Item::running(identity);
        item.set_windows(list);
        items.insert(end, item);
    }
}

/// Primeiro e último lugar que um app arrastado pode ocupar. O Explorador não sai do início.
pub fn movable_range(items: &[Item]) -> Option<(usize, usize)> {
    let apps = items.iter().filter(|item| item.is_app()).count();
    (apps > 1).then(|| (1, apps - 1))
}

/// Avança as animações, remove o que terminou de sair e informa se ainda há movimento.
pub fn advance(items: &mut Vec<Item>, dt: f32) -> bool {
    let moving = items.iter_mut().fold(false, |moving, item| item.advance(dt) | moving);
    items.retain(|item| !item.leaving || item.presence > 0.0);
    moving
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: usize, exe: &str) -> (HWND, AppIdentity) {
        (HWND(id as _), AppIdentity::from_exe(exe))
    }

    fn base() -> Vec<Item> {
        vec![
            Item::new(Kind::Pinned, "A".into(), "c:\\a.exe".into(), "C:\\a.exe".into()),
            Item::new(Kind::Separator, String::new(), String::new(), String::new()),
            Item::new(Kind::Trash, "Lixeira".into(), String::new(), String::new()),
        ]
    }

    #[test]
    fn windows_are_grouped_by_app() {
        let mut items = base();
        sync(&mut items, vec![window(1, "C:\\A.exe"), window(2, "C:\\b.exe"), window(3, "c:\\a.EXE")]);
        assert_eq!(items[0].windows.len(), 2);
        assert_eq!((items[1].kind, items[1].key.as_str()), (Kind::Running, "c:\\b.exe"));
        assert_eq!(items[2].kind, Kind::Separator);
    }

    #[test]
    fn icon_can_be_named_after_the_app_or_the_program() {
        let item =
            |key: &str| Item::new(Kind::Pinned, "Brave".into(), key.into(), "C:\\x\\Atalho.lnk".into());
        assert_eq!(item("c:\\x\\brave.exe").icon_names(), ["Brave", "brave", "Atalho"]);
    }

    #[test]
    fn closed_app_leaves_and_pinned_stays() {
        let mut items = base();
        sync(&mut items, vec![window(1, "C:\\a.exe"), window(2, "C:\\b.exe")]);
        while advance(&mut items, 0.05) {}
        assert_eq!(items.len(), 4);
        sync(&mut items, vec![]);
        while advance(&mut items, 0.05) {}
        assert_eq!(items.len(), 3);
        assert!(items[0].windows.is_empty());
    }

    #[test]
    fn unpinned_app_leaves_only_without_windows() {
        let mut items = base();
        sync(&mut items, vec![window(1, "C:\\a.exe")]);
        items[0].toggle_pin();
        while advance(&mut items, 0.05) {}
        assert_eq!((items.len(), items[0].kind), (3, Kind::Running));
        items[0].toggle_pin();
        sync(&mut items, vec![]);
        items[0].toggle_pin();
        while advance(&mut items, 0.05) {}
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn first_item_and_trash_do_not_move() {
        let mut items = base();
        assert_eq!(movable_range(&items), None);
        sync(&mut items, vec![window(2, "C:\\b.exe"), window(3, "C:\\c.exe")]);
        assert_eq!(movable_range(&items), Some((1, 2)));
    }

    #[test]
    fn app_reopened_while_leaving_returns() {
        let mut items = base();
        sync(&mut items, vec![window(2, "C:\\b.exe")]);
        while advance(&mut items, 0.05) {}
        sync(&mut items, vec![]);
        advance(&mut items, 0.05);
        sync(&mut items, vec![window(5, "C:\\b.exe")]);
        while advance(&mut items, 0.05) {}
        assert_eq!(items.len(), 4);
        assert_eq!(items[1].presence, 1.0);
    }
}
