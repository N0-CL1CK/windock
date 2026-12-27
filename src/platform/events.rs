//! Avisos do Windows sobre janelas, repassados como mensagens para a dock.

use super::thumbnail;
use std::cell::Cell;
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook},
        WindowsAndMessaging::*,
    },
};

thread_local! {
    static TARGET: Cell<Option<Messages>> = const { Cell::new(None) };
}

/// Mensagens enviadas para `target` em cada caso.
#[derive(Clone, Copy)]
pub struct Messages {
    pub target: HWND,
    /// A lista de janelas pode ter mudado.
    pub list_changed: u32,
    /// A janela ativa mudou de tamanho ou posição.
    pub foreground_moved: u32,
    /// Uma janela foi minimizada; ela vai em `WPARAM`.
    pub minimized: u32,
}

/// Os avisos chegam na thread que chamou esta função, que precisa ter um loop de mensagens.
pub fn subscribe(messages: Messages) {
    TARGET.set(Some(messages));
    let ranges = [
        (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
        // Fim de um arraste, também nos programas que arrastam a janela por conta própria.
        (EVENT_SYSTEM_CAPTUREEND, EVENT_SYSTEM_MOVESIZEEND),
        (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZESTART),
        (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
        (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
        (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
    ];
    for (first, last) in ranges {
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        unsafe { SetWinEventHook(first, last, None, Some(on_event), 0, 0, flags) };
    }
}

unsafe extern "system" fn on_event(
    _: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if object != OBJID_WINDOW.0 || child != 0 {
        return;
    }
    let Some(messages) = TARGET.get() else { return };
    unsafe {
        let moved = matches!(event, EVENT_SYSTEM_FOREGROUND | EVENT_OBJECT_LOCATIONCHANGE);
        if moved && hwnd == GetForegroundWindow() {
            thumbnail::track(hwnd);
        }
        let message = match event {
            EVENT_OBJECT_LOCATIONCHANGE if hwnd == GetForegroundWindow() => messages.foreground_moved,
            EVENT_SYSTEM_CAPTUREEND | EVENT_SYSTEM_MOVESIZEEND => messages.foreground_moved,
            EVENT_SYSTEM_MOVESIZESTART => return,
            EVENT_SYSTEM_MINIMIZESTART => messages.minimized,
            EVENT_OBJECT_LOCATIONCHANGE => return,
            // Uma janela já destruída não informa mais se era de nível superior.
            EVENT_OBJECT_SHOW | EVENT_OBJECT_HIDE if GetAncestor(hwnd, GA_ROOT) != hwnd => return,
            _ => messages.list_changed,
        };
        let _ = PostMessageW(Some(messages.target), message, WPARAM(hwnd.0 as usize), LPARAM(0));
    }
}
