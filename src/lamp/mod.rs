//! Efeito "magic lamp": a janela é sugada pelo ícone dela na dock ao minimizar, e sai dele ao voltar.

mod shape;

use crate::{
    platform::{
        thumbnail::{self, Frame, Thumbnail},
        windows as apps,
    },
    render::{self, Surface},
};
use shape::Shape;
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Direct2D::{Common::D2D_RECT_F, *},
    UI::WindowsAndMessaging::{DestroyWindow, IsIconic, SW_SHOWNOACTIVATE, ShowWindow},
};
use windows::core::Result;

const DURATION: f32 = 0.42;
/// Abaixo disso não há caminho para a janela percorrer.
const MIN_DISTANCE: i32 = 80;
/// Depois de pedir a janela de volta: espera ela aparecer antes de tirar a imagem.
const HANDOVER: Duration = Duration::from_millis(60);
const HANDOVER_LIMIT: Duration = Duration::from_millis(500);

/// Ícone que recebe a janela, em pixels da tela.
#[derive(Clone, Copy)]
pub struct Target {
    pub x: i32,
    pub y: i32,
    pub width: f32,
    /// Janela da dock: o efeito passa por trás dela.
    pub dock: HWND,
}

#[derive(Clone, Copy, PartialEq)]
enum Direction {
    Minimize,
    Restore,
}

struct Lamp {
    source: HWND,
    direction: Direction,
    layer: HWND,
    surface: Option<Surface>,
    image: ID2D1Bitmap1,
    shape: Shape,
    started: Instant,
    /// A janela foi pedida de volta.
    asked: Option<Instant>,
    /// A janela apareceu.
    back: Option<Instant>,
}

thread_local! {
    static LAMP: RefCell<Option<Lamp>> = const { RefCell::new(None) };
}

/// A janela acabou de minimizar.
pub fn minimize(source: HWND, target: Target) {
    let Some(frame) = usable(source, target) else { return };
    start(source, frame, target, Direction::Minimize);
}

/// Traz a janela para frente, com o efeito se ela estiver minimizada.
pub fn focus(source: HWND, target: Option<Target>) {
    let iconic = unsafe { IsIconic(source) }.as_bool();
    let ready = target.filter(|_| iconic).and_then(|target| Some((usable(source, target)?, target)));
    if !ready.is_some_and(|(frame, target)| start(source, frame, target, Direction::Restore)) {
        apps::focus(source);
    }
}

fn usable(source: HWND, target: Target) -> Option<Frame> {
    thumbnail::frame(source).filter(|frame| target.y - frame.visible.top >= MIN_DISTANCE)
}

/// Informa se o efeito começou.
fn start(source: HWND, frame: Frame, target: Target, direction: Direction) -> bool {
    close();
    match Lamp::new(source, frame, target, direction) {
        Ok(lamp) => {
            LAMP.set(Some(lamp));
            true
        }
        Err(error) => {
            eprintln!("efeito ao minimizar não mostrado: {error}");
            false
        }
    }
}

pub fn animating() -> bool {
    LAMP.with_borrow(Option::is_some)
}

pub fn frame() {
    let Some(mut lamp) = LAMP.take() else { return };
    match lamp.advance() {
        Ok(true) => LAMP.set(Some(lamp)),
        Ok(false) => lamp.finish(),
        Err(error) => {
            eprintln!("efeito interrompido: {error}");
            lamp.finish();
        }
    }
}

/// Encerra o efeito em andamento.
pub fn close() {
    if let Some(lamp) = LAMP.take() {
        lamp.finish();
    }
}

impl Lamp {
    fn new(source: HWND, frame: Frame, target: Target, direction: Direction) -> Result<Self> {
        let window = frame.visible;
        let half = target.width as i32;
        let area = RECT {
            left: window.left.min(target.x - half),
            top: window.top,
            right: window.right.max(target.x + half),
            bottom: window.bottom.max(target.y),
        };
        // Ao minimizar, a miniatura ocupa o lugar da janela enquanto a imagem é copiada.
        let thumbnail = Thumbnail::show(source, frame, target.dock, direction == Direction::Minimize)?;
        let pixels = thumbnail.capture(frame)?;

        let layer = thumbnail::layer(Some(target.dock), area)?;
        let lamp = || -> Result<Self> {
            let (width, height) = (area.right - area.left, area.bottom - area.top);
            let surface = Surface::new(layer, width as u32, height as u32)?;
            Ok(Self {
                source,
                direction,
                layer,
                image: surface.bitmap(&pixels)?,
                surface: Some(surface),
                shape: Shape {
                    left: (window.left - area.left) as f32,
                    top: 0.0,
                    right: (window.right - area.left) as f32,
                    bottom: (window.bottom - area.top) as f32,
                    target_x: (target.x - area.left) as f32,
                    target_y: (target.y - area.top) as f32,
                    target_width: target.width,
                },
                started: Instant::now(),
                asked: None,
                back: None,
            })
        };
        let mut lamp = lamp().inspect_err(|_| drop(unsafe { DestroyWindow(layer) }))?;
        lamp.draw(if direction == Direction::Minimize { 0.0 } else { 1.0 })?;
        let _ = unsafe { ShowWindow(layer, SW_SHOWNOACTIVATE) };
        lamp.started = Instant::now();
        Ok(lamp)
    }

    /// Informa se ainda há o que mostrar.
    fn advance(&mut self) -> Result<bool> {
        let progress = (self.started.elapsed().as_secs_f32() / DURATION).min(1.0);
        if self.direction == Direction::Minimize {
            self.draw(progress)?;
            return Ok(progress < 1.0);
        }
        self.draw(1.0 - progress)?;
        if progress < 1.0 {
            return Ok(true);
        }
        let asked = *self.asked.get_or_insert_with(|| {
            apps::focus(self.source);
            Instant::now()
        });
        if self.back.is_none() && !unsafe { IsIconic(self.source) }.as_bool() {
            self.back = Some(Instant::now());
        }
        let shown = self.back.is_some_and(|back| back.elapsed() >= HANDOVER);
        Ok(!shown && asked.elapsed() < HANDOVER_LIMIT)
    }

    fn draw(&self, progress: f32) -> Result<()> {
        let Some(surface) = &self.surface else { return Ok(()) };
        surface.frame(|surface| draw(surface, &self.image, &self.shape, progress))
    }

    /// Não deixa para trás uma janela que o usuário pediu de volta.
    fn finish(self) {
        if self.direction == Direction::Restore && self.asked.is_none() {
            apps::focus(self.source);
        }
        drop(self);
        // A imagem da janela pode passar de 10 MB; sem isto a placa de vídeo a guardaria.
        render::trim();
    }
}

impl Drop for Lamp {
    fn drop(&mut self) {
        // A superfície precisa ser solta antes da janela dela.
        self.surface = None;
        let _ = unsafe { DestroyWindow(self.layer) };
    }
}

fn draw(surface: &Surface, image: &ID2D1Bitmap1, shape: &Shape, progress: f32) {
    let size = unsafe { image.GetSize() };
    for row in shape.rows(progress) {
        let place = D2D_RECT_F { left: row.left, top: row.y, right: row.right, bottom: row.y + 1.0 };
        let part = D2D_RECT_F {
            left: 0.0,
            top: row.source.start * size.height,
            right: size.width,
            bottom: row.source.end * size.height,
        };
        let mode = D2D1_INTERPOLATION_MODE_LINEAR;
        unsafe { surface.context.DrawBitmap(image, Some(&place), 1.0, mode, Some(&part), None) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{platform::shell::IconPixels, render::snapshot::Snapshot};

    /// Grava `target/snapshots/lampada-*.png` para conferência visual.
    #[test]
    fn stages() {
        let folder = std::path::Path::new("target/snapshots");
        std::fs::create_dir_all(folder).unwrap();
        let (width, height) = (700u32, 420u32);
        let mut data = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let line = y > 40 && y % 24 < 8 && x > 30 && x < 640 - (y * 7) % 200;
                let shade = if line { 90 } else { 245 };
                data.extend(if y < 32 { [200, 120, 40, 255] } else { [shade, shade, shade, 255] });
            }
        }
        let target = Snapshot::new(900, 640).unwrap();
        let image = target.surface.bitmap(&IconPixels { width, height, data }).unwrap();
        let shape = Shape {
            left: 40.0,
            top: 20.0,
            right: 740.0,
            bottom: 440.0,
            target_x: 620.0,
            target_y: 620.0,
            target_width: 40.0,
        };
        for (name, progress) in [("0", 0.0), ("1", 0.2), ("2", 0.4), ("3", 0.6), ("4", 0.8)] {
            target.surface.draw(|surface| draw(surface, &image, &shape, progress)).unwrap();
            target.save(&folder.join(format!("lampada-{name}.png"))).unwrap();
        }
    }
}
