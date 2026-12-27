//! Reserva espaço em uma borda da tela, para janelas maximizadas não ficarem sob a dock ou a barra.

use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::Shell::*,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Edge {
    Top,
    Bottom,
}

pub struct AppBar {
    hwnd: HWND,
    edge: Edge,
    /// Mensagem que o Windows envia quando outras barras mudam.
    callback: u32,
    registered: bool,
    reserved: RECT,
}

impl AppBar {
    pub fn new(hwnd: HWND, edge: Edge, callback: u32) -> Self {
        Self { hwnd, edge, callback, registered: false, reserved: RECT::default() }
    }

    /// Libera o espaço de uma janela que terminou sem se despedir. O Windows aceita o pedido
    /// mesmo com a janela já destruída, e sem ele a área ficaria presa.
    pub fn release_for(hwnd: HWND) {
        Self { registered: true, ..Self::new(hwnd, Edge::Bottom, 0) }.release();
    }

    fn send(&self, message: u32, rc: RECT) -> RECT {
        let mut data = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: self.hwnd,
            uCallbackMessage: self.callback,
            uEdge: if self.edge == Edge::Top { ABE_TOP } else { ABE_BOTTOM },
            rc,
            ..Default::default()
        };
        unsafe { SHAppBarMessage(message, &mut data) };
        data.rc
    }

    fn register(&mut self) {
        if !self.registered {
            self.send(ABM_NEW, RECT::default());
            self.registered = true;
        }
    }

    /// Ponto da tela mais próximo da borda que não é ocupado por outra barra.
    pub fn free_position(&mut self, screen: RECT) -> i32 {
        self.register();
        match self.edge {
            Edge::Top => self.send(ABM_QUERYPOS, RECT { bottom: screen.top + 1, ..screen }).top,
            Edge::Bottom => self.send(ABM_QUERYPOS, RECT { top: screen.bottom - 1, ..screen }).bottom,
        }
    }

    /// Reserva `size` pixels a partir de `position`. Zero libera o espaço.
    pub fn reserve(&mut self, screen: RECT, position: i32, size: i32) {
        self.register();
        let rect = match self.edge {
            Edge::Top => RECT { top: position, bottom: position + size, ..screen },
            Edge::Bottom => RECT { top: position - size, bottom: position, ..screen },
        };
        // Cada pedido avisa todas as janelas; repetir o mesmo geraria um ciclo de avisos.
        if rect != self.reserved {
            self.reserved = rect;
            self.send(ABM_SETPOS, rect);
        }
    }

    pub fn release(&mut self) {
        if self.registered {
            self.send(ABM_REMOVE, RECT::default());
            self.forget();
        }
    }

    /// O Explorer reiniciou e perdeu os registros.
    pub fn forget(&mut self) {
        self.registered = false;
        self.reserved = RECT::default();
    }
}
