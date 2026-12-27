//! Superfícies transparentes aceleradas pela GPU, presas a janelas.

mod decode;
mod fonts;
#[cfg(test)]
pub mod snapshot;
mod text;

pub use decode::decode;
pub use fonts::{font_available, set_font};
pub use text::{Align, Style};

use crate::platform::shell::IconPixels;
use std::{cell::RefCell, collections::HashMap, mem::ManuallyDrop, rc::Rc};
use windows::Win32::{
    Foundation::{HMODULE, HWND},
    Graphics::{
        Direct2D::{Common::*, *},
        Direct3D::{D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP},
        Direct3D11::*,
        DirectComposition::*,
        DirectWrite::*,
        Dxgi::{Common::*, *},
    },
};
use windows::core::{Interface, Result, w};

/// Dispositivos da placa de vídeo, compartilhados por todas as janelas.
pub struct Gpu {
    d3d: ID3D11Device,
    d2d: ID2D1Device,
    composition: IDCompositionDevice,
    dxgi: IDXGIFactory2,
    write: IDWriteFactory,
    fonts: RefCell<fonts::Fonts>,
    /// Imagens já enviadas à placa. Somem junto com o dispositivo, se ele for perdido.
    images: RefCell<HashMap<String, Option<ID2D1Bitmap1>>>,
}

thread_local! {
    static GPU: RefCell<Option<Rc<Gpu>>> = const { RefCell::new(None) };
}

const MAX_IMAGES: usize = 300;

/// Libera a placa de vídeo. As superfícies precisam ter sido soltas antes.
pub fn shutdown() {
    GPU.set(None);
}

/// O gerenciador de janelas do Windows reiniciou e esqueceu o conteúdo de todas as janelas, sem que
/// desenhar passe a dar erro. As superfícies atuais deixam de valer; veja `Surface::is_current`.
pub fn reset() {
    GPU.set(None);
}

/// Solta uma imagem que não será mais usada.
pub fn forget_image(key: &str) {
    if let Some(gpu) = GPU.with_borrow(Clone::clone) {
        gpu.images.borrow_mut().remove(key);
    }
}

/// Devolve a memória de vídeo que ficou guardada para reuso.
pub fn trim() {
    if let Some(gpu) = GPU.with_borrow(Clone::clone) {
        unsafe {
            gpu.d2d.ClearResources(0);
            if let Ok(context) = gpu.d3d.GetImmediateContext() {
                context.Flush();
            }
            if let Ok(device) = gpu.d3d.cast::<IDXGIDevice3>() {
                device.Trim();
            }
        }
    }
}

impl Gpu {
    fn shared() -> Result<Rc<Self>> {
        if let Some(gpu) = GPU.with_borrow(Clone::clone) {
            return Ok(gpu);
        }
        let gpu = Rc::new(Self::new()?);
        GPU.set(Some(gpu.clone()));
        Ok(gpu)
    }

    fn new() -> Result<Self> {
        unsafe {
            let d3d =
                create_device(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| create_device(D3D_DRIVER_TYPE_WARP))?;
            let device: IDXGIDevice1 = d3d.cast()?;
            // Sem fila de quadros, a ampliação acompanha o mouse sem atraso.
            device.SetMaximumFrameLatency(1)?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            Ok(Self {
                fonts: RefCell::new(fonts::Fonts::chosen(&write)),
                d2d: factory.CreateDevice(&device)?,
                composition: DCompositionCreateDevice(&device)?,
                dxgi: device.GetAdapter()?.GetParent()?,
                write,
                images: RefCell::default(),
                d3d,
            })
        }
    }

    /// Descarta o dispositivo perdido. Se outra janela já criou um novo, ele é mantido.
    fn discard(self: &Rc<Self>) {
        GPU.with_borrow_mut(|current| {
            if current.as_ref().is_some_and(|gpu| Rc::ptr_eq(gpu, self)) {
                *current = None;
            }
        });
    }
}

pub struct Surface {
    pub context: ID2D1DeviceContext,
    pub brush: ID2D1SolidColorBrush,
    gpu: Rc<Gpu>,
    /// Ausente nas superfícies de teste, que não têm janela.
    window: Option<WindowTarget>,
}

struct WindowTarget {
    swapchain: IDXGISwapChain1,
    // Mantidos vivos: soltar qualquer um deles apaga o conteúdo da janela.
    _composition: (IDCompositionTarget, IDCompositionVisual),
}

pub struct Label {
    pub layout: IDWriteTextLayout,
    pub width: f32,
    pub height: f32,
}

pub fn color(r: f32, g: f32, b: f32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r, g, b, a }
}

const PIXEL_FORMAT: D2D1_PIXEL_FORMAT =
    D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };

fn create_device(driver: D3D_DRIVER_TYPE) -> Result<ID3D11Device> {
    let mut device = None;
    unsafe {
        D3D11CreateDevice(
            None,
            driver,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )?;
    }
    Ok(device.expect("D3D11CreateDevice teve sucesso sem devolver o dispositivo"))
}

fn bitmap_properties(options: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: PIXEL_FORMAT,
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: options,
        colorContext: ManuallyDrop::new(None),
    }
}

impl Surface {
    pub fn new(hwnd: HWND, width: u32, height: u32) -> Result<Self> {
        unsafe {
            let gpu = Gpu::shared()?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: width.max(1),
                Height: height.max(1),
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let create = || -> Result<Self> {
                let swapchain = gpu.dxgi.CreateSwapChainForComposition(&gpu.d3d, &desc, None)?;
                let window_target = gpu.composition.CreateTargetForHwnd(hwnd, true)?;
                let visual = gpu.composition.CreateVisual()?;
                visual.SetContent(&swapchain)?;
                window_target.SetRoot(&visual)?;
                gpu.composition.Commit()?;

                let surface = Self::with_context(gpu.clone())?;
                let back_buffer: IDXGISurface = swapchain.GetBuffer(0)?;
                let options = bitmap_properties(D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW);
                let target = surface.context.CreateBitmapFromDxgiSurface(&back_buffer, Some(&options))?;
                surface.context.SetTarget(&target);
                let window = WindowTarget { swapchain, _composition: (window_target, visual) };
                Ok(Self { window: Some(window), ..surface })
            };
            create().inspect_err(|_| gpu.discard())
        }
    }

    fn with_context(gpu: Rc<Gpu>) -> Result<Self> {
        unsafe {
            let context = gpu.d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            // ClearType não funciona sobre fundo transparente.
            context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = context.CreateSolidColorBrush(&color(0.0, 0.0, 0.0, 1.0), None)?;
            Ok(Self { context, brush, gpu, window: None })
        }
    }

    /// Se ainda vale. Uma superfície de um dispositivo descartado não aparece mais na tela.
    pub fn is_current(&self) -> bool {
        GPU.with_borrow(|current| current.as_ref().is_some_and(|gpu| Rc::ptr_eq(gpu, &self.gpu)))
    }

    /// Desenha um quadro e espera a atualização do monitor.
    pub fn frame(&self, draw: impl FnOnce(&Self)) -> Result<()> {
        self.draw(draw)?;
        self.present()
    }

    /// Desenha sem mostrar.
    pub fn draw(&self, draw: impl FnOnce(&Self)) -> Result<()> {
        unsafe {
            self.context.BeginDraw();
            self.context.Clear(Some(&color(0.0, 0.0, 0.0, 0.0)));
            draw(self);
            self.context.EndDraw(None, None).inspect_err(|_| self.gpu.discard())
        }
    }

    pub fn present(&self) -> Result<()> {
        let Some(window) = &self.window else { return Ok(()) };
        unsafe { window.swapchain.Present(1, DXGI_PRESENT(0)) }.ok().inspect_err(|_| self.gpu.discard())
    }

    /// Imagem guardada na placa de vídeo sob `key`; `load` só roda na primeira vez.
    pub fn image(&self, key: &str, load: impl FnOnce() -> Option<IconPixels>) -> Option<ID2D1Bitmap1> {
        if let Some(image) = self.gpu.images.borrow().get(key) {
            return image.clone();
        }
        let image = load().and_then(|pixels| self.bitmap(&pixels).ok());
        let mut images = self.gpu.images.borrow_mut();
        if images.len() >= MAX_IMAGES {
            images.clear();
        }
        images.insert(key.to_owned(), image.clone());
        image
    }

    pub fn bitmap(&self, icon: &IconPixels) -> Result<ID2D1Bitmap1> {
        let properties = bitmap_properties(D2D1_BITMAP_OPTIONS_NONE);
        let size = D2D_SIZE_U { width: icon.width, height: icon.height };
        unsafe {
            self.context.CreateBitmap(size, Some(icon.data.as_ptr().cast()), icon.width * 4, &properties)
        }
    }

    pub fn label(&self, text: &str, size: f32) -> Result<Label> {
        let text: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let fonts = self.gpu.fonts.borrow();
            let (family, collection) = fonts.family(size);
            let format = self.gpu.write.CreateTextFormat(
                family,
                collection,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("pt-BR"),
            )?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let layout = self.gpu.write.CreateTextLayout(&text, &format, 2000.0, 200.0)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            Ok(Label { layout, width: metrics.width, height: metrics.height })
        }
    }

    pub fn fill_round(&self, rect: D2D_RECT_F, radius: f32, fill: D2D1_COLOR_F) {
        let shape = D2D1_ROUNDED_RECT { rect, radiusX: radius, radiusY: radius };
        unsafe {
            self.brush.SetColor(&fill);
            self.context.FillRoundedRectangle(&shape, &self.brush);
        }
    }

    pub fn stroke_round(&self, rect: D2D_RECT_F, radius: f32, width: f32, stroke: D2D1_COLOR_F) {
        let shape = D2D1_ROUNDED_RECT { rect, radiusX: radius, radiusY: radius };
        unsafe {
            self.brush.SetColor(&stroke);
            self.context.DrawRoundedRectangle(&shape, &self.brush, width, None);
        }
    }
}
