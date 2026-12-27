//! Painel: Calendário.

use crate::ui::{Align, Rect, Style, Ui, View};
use std::time::Duration;
use windows::Win32::System::SystemInformation::GetLocalTime;

pub const WIDTH: f32 = 280.0;

const PAD: f32 = 14.0;
const CELL: f32 = (WIDTH - 2.0 * PAD) / 7.0;
const ROW: f32 = 30.0;
/// Onde começa a primeira semana.
const GRID_TOP: f32 = 62.0;

const MONTHS: [&str; 12] = [
    "Janeiro",
    "Fevereiro",
    "Março",
    "Abril",
    "Maio",
    "Junho",
    "Julho",
    "Agosto",
    "Setembro",
    "Outubro",
    "Novembro",
    "Dezembro",
];

#[derive(Debug, Clone, Copy, PartialEq)]
struct Month {
    year: i32,
    /// De 1 a 12.
    month: u32,
}

impl Month {
    fn shifted(self, by: i32) -> Self {
        let index = self.year * 12 + self.month as i32 - 1 + by;
        Self { year: index.div_euclid(12), month: index.rem_euclid(12) as u32 + 1 }
    }

    fn days(self) -> u32 {
        let leap = self.year % 4 == 0 && (self.year % 100 != 0 || self.year % 400 == 0);
        match self.month {
            2 if leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        }
    }

    /// Dia da semana do dia 1, com domingo em zero (método de Sakamoto).
    fn first_weekday(self) -> u32 {
        const OFFSETS: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
        let year = if self.month < 3 { self.year - 1 } else { self.year };
        let leaps = year / 4 - year / 100 + year / 400;
        (year + leaps + OFFSETS[self.month as usize - 1] + 1).rem_euclid(7) as u32
    }

    /// As seis semanas exibidas, completadas com os dias dos meses vizinhos.
    fn grid(self) -> [(Month, u32); 42] {
        let lead = self.first_weekday();
        let previous = self.shifted(-1);
        std::array::from_fn(|index| {
            let index = index as u32;
            if index < lead {
                (previous, previous.days() - lead + index + 1)
            } else if index < lead + self.days() {
                (self, index - lead + 1)
            } else {
                (self.shifted(1), index - lead - self.days() + 1)
            }
        })
    }
}

#[derive(Default)]
pub struct Calendar {
    /// Mês exibido; `None` acompanha o mês de hoje.
    shown: Option<Month>,
    /// Sobra da roda: touchpads mandam frações de passo.
    wheel: f32,
}

impl Calendar {
    fn draw(&mut self, ui: &mut Ui<'_>, today: (Month, u32)) {
        self.wheel += ui.wheel(Rect::new(0.0, 0.0, ui.width(), ui.height()));
        // Roda para cima volta no tempo, como uma lista.
        let mut step = -(self.wheel.trunc() as i32);
        self.wheel = self.wheel.fract();

        let month = self.shown.unwrap_or(today.0);
        let title = format!("{} de {}", MONTHS[month.month as usize - 1], month.year);
        let bold = Style { weight: 600, ..ui.style(14.0) };
        let title_width = ui.measure(&title, bold, WIDTH).0.ceil();
        let title_area = Rect::new(PAD - 6.0, 8.0, title_width + 12.0, 28.0);
        let today_clicked = ui.hot(title_area, 6.0);
        ui.text(Rect::new(PAD, 8.0, title_width + 2.0, 28.0), &title, bold);
        for (x, glyph, by) in [(WIDTH - 68.0, '\u{E76B}', -1), (WIDTH - 38.0, '\u{E76C}', 1)] {
            let arrow = Rect::new(x, 8.0, 28.0, 28.0);
            if ui.hot(arrow, 6.0) {
                step += by;
            }
            ui.glyph(arrow, glyph, 11.0, ui.theme.text);
        }
        if today_clicked {
            self.shown = None;
        } else if step != 0 {
            self.shown = Some(month.shifted(step)).filter(|&shown| shown != today.0);
        }

        // Desenha o mês já atualizado.
        let month = self.shown.unwrap_or(today.0);
        let center = Style { align: Align::Center, ..ui.style(13.0) };
        for (column, letter) in ["D", "S", "T", "Q", "Q", "S", "S"].into_iter().enumerate() {
            let area = Rect::new(PAD + CELL * column as f32, 40.0, CELL, 20.0);
            ui.text(area, letter, Style { size: 11.0, weight: 600, color: ui.theme.text_dim, ..center });
        }
        for (index, (of, day)) in month.grid().into_iter().enumerate() {
            let (column, row) = ((index % 7) as f32, (index / 7) as f32);
            let area = Rect::new(PAD + CELL * column, GRID_TOP + ROW * row, CELL, ROW);
            let is_today = (of, day) == today;
            let color = match () {
                _ if is_today && of == month => ui.theme.on_accent,
                _ if of == month => ui.theme.text,
                _ => ui.theme.text_dim,
            };
            if is_today && of == month {
                let circle = Rect::new(area.x + (CELL - 26.0) / 2.0, area.y + 2.0, 26.0, 26.0);
                ui.fill(circle, 13.0, ui.theme.accent);
            }
            ui.text(area, &day.to_string(), Style { color, ..center });
        }
        ui.set_height(GRID_TOP + 6.0 * ROW + 8.0);
    }
}

impl View for Calendar {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let now = unsafe { GetLocalTime() };
        let month = Month { year: now.wYear.into(), month: now.wMonth.into() };
        // Com o painel aberto na virada do dia, o destaque muda junto.
        let passed = u64::from(now.wHour) * 3600 + u64::from(now.wMinute) * 60 + u64::from(now.wSecond);
        ui.wake_in(Duration::from_secs(86_400u64.saturating_sub(passed).max(1)));
        self.draw(ui, (month, now.wDay.into()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{Input, snapshot};

    fn month(year: i32, month: u32) -> Month {
        Month { year, month }
    }

    #[test]
    fn leap_years() {
        assert_eq!(month(2024, 2).days(), 29);
        assert_eq!(month(2026, 2).days(), 28);
        assert_eq!(month(2000, 2).days(), 29);
        assert_eq!(month(2100, 2).days(), 28);
        assert_eq!((1..=12).map(|m| month(2026, m).days()).sum::<u32>(), 365);
    }

    #[test]
    fn months_cross_years() {
        assert_eq!(month(2026, 12).shifted(1), month(2027, 1));
        assert_eq!(month(2027, 1).shifted(-1), month(2026, 12));
        assert_eq!(month(2026, 6).shifted(-18), month(2024, 12));
    }

    #[test]
    fn months_start_on_any_weekday() {
        // Um mês de 2026 para cada dia da semana, de domingo a sábado.
        let starts = [2, 6, 12, 4, 1, 5, 8].map(|m| month(2026, m).first_weekday());
        assert_eq!(starts, [0, 1, 2, 3, 4, 5, 6]);
        assert_eq!(month(2024, 3).first_weekday(), 5);
        assert_eq!(month(2000, 1).first_weekday(), 6);
    }

    #[test]
    fn grid_is_completed_by_neighbors() {
        let grid = month(2026, 12).grid();
        assert_eq!(grid[0], (month(2026, 11), 29));
        assert_eq!(grid[2], (month(2026, 12), 1));
        assert_eq!(grid[32], (month(2026, 12), 31));
        assert_eq!(grid[33], (month(2027, 1), 1));
        assert_eq!(grid[41], (month(2027, 1), 9));
        // Fevereiro que começa no domingo não mostra dias anteriores.
        assert_eq!(month(2026, 2).grid()[0], (month(2026, 2), 1));
    }

    struct Fixed(Calendar, (Month, u32));

    impl View for Fixed {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.0.draw(ui, self.1);
        }
    }

    fn click(x: f32, y: f32) -> Input {
        Input { cursor: Some((x, y)), press: Some((x, y)), released: true, ..Default::default() }
    }

    /// Grava `target/snapshots/calendar-*.png` para conferência visual.
    #[test]
    fn screens() {
        let folder = std::path::Path::new("target/snapshots");
        std::fs::create_dir_all(folder).unwrap();
        let today = (month(2026, 12), 26);
        let wheel = |steps| Input { cursor: Some((100.0, 100.0)), wheel: steps, ..Default::default() };
        let (previous, next) = (click(226.0, 22.0), click(256.0, 22.0));
        for dark in [true, false] {
            let theme = if dark { "dark" } else { "light" };
            let mut view = Fixed(Calendar::default(), today);
            let path = folder.join(format!("calendar-{theme}.png"));
            assert_eq!(snapshot(&mut view, (WIDTH, 250.0), dark, &[], &path), 250.0);
            assert_eq!(view.0.shown, None);

            let path = folder.join(format!("calendar-next-{theme}.png"));
            snapshot(&mut view, (WIDTH, 250.0), dark, &[next], &path);
            assert_eq!(view.0.shown, Some(month(2027, 1)));
            // Os passos seguintes só conferem o estado.
            let path = folder.join("calendar-steps.png");
            snapshot(&mut view, (WIDTH, 250.0), dark, &[previous, wheel(1.0)], &path);
            assert_eq!(view.0.shown, Some(month(2026, 11)));
            // Meio passo de touchpad só vale somado a outro meio.
            snapshot(&mut view, (WIDTH, 250.0), dark, &[wheel(-0.5)], &path);
            assert_eq!(view.0.shown, Some(month(2026, 11)));
            snapshot(&mut view, (WIDTH, 250.0), dark, &[wheel(-0.5)], &path);
            assert_eq!(view.0.shown, None);
            snapshot(&mut view, (WIDTH, 250.0), dark, &[next, next, click(60.0, 22.0)], &path);
            assert_eq!(view.0.shown, None);
            std::fs::remove_file(path).unwrap();
        }
    }
}
