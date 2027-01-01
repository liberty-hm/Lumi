//! Кружок со стрелкой, который летит от места щелчка к кнопке загрузок. Своё прозрачное окошко поверх сайта:
//! саму страницу оно не трогает, а щелчки проходят сквозь него.
use std::time::{Duration, Instant};

use windows::{Win32::{Foundation::HWND, UI::WindowsAndMessaging::*}, core::PCWSTR};

use crate::rim::paint;

const TIME: Duration = Duration::from_millis(640);
/// Радиус кружка в полную величину, в точках интерфейса
const SIZE: f64 = 21.0;

pub struct Fly {
    host: HWND,
    from: (f64, f64),
    to: (f64, f64),
    scale: f64,
    /// Цвет кружка и стрелки на нём
    look: [[u8; 3]; 2],
    since: Instant,
}

/// Расстояние от точки до отрезка
fn far((x, y): (f64, f64), (ax, ay): (f64, f64), (bx, by): (f64, f64)) -> f64 {
    let (dx, dy) = (bx - ax, by - ay);
    let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (x - ax - t * dx).hypot(y - ay - t * dy)
}

/// Стрелка вниз над чертой: тот же значок, что и у кнопки загрузок
fn arrow(p: (f64, f64)) -> f64 {
    [((0.0, -8.0), (0.0, 3.5)), ((-4.5, -1.0), (0.0, 3.5)), ((4.5, -1.0), (0.0, 3.5)), ((-7.0, 8.0), (7.0, 8.0))].iter().map(|(a, b)| far(p, *a, *b)).fold(f64::MAX, f64::min) - 1.1
}

/// Где кружок в эту долю пути, какой он величины и насколько виден
fn place(from: (f64, f64), to: (f64, f64), t: f64) -> (f64, f64, f64, f64) {
    // Сначала выпрыгивает на месте, потом разгоняется и мягко садится
    let s = ((t - 0.12) / 0.88).clamp(0.0, 1.0);
    let k = if s < 0.5 { 4.0 * s.powi(3) } else { 1.0 - (2.0 - 2.0 * s).powi(3) / 2.0 };
    // Дуга: по высоте уходит раньше, чем по ширине
    let up = 1.0 - (1.0 - k).powf(1.55);
    let born = (t / 0.16).min(1.0);
    let size = (1.0 - (1.0 - born).powi(3)) * (1.0 - 0.55 * k);
    (from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * up, size, born.min((1.0 - t) / 0.1).clamp(0.0, 1.0))
}

impl Fly {
    /// `from` и `to` — в пикселях окна
    pub fn new(parent: HWND, class: PCWSTR, from: (f64, f64), to: (f64, f64), scale: f64, look: [[u8; 3]; 2]) -> Option<Self> {
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
        let host = unsafe { CreateWindowExW(style, class, PCWSTR::null(), WS_CHILD | WS_CLIPSIBLINGS, 0, 0, 1, 1, Some(parent), None, None, None) };
        Some(Self { host: host.ok()?, from, to, scale, look, since: Instant::now() })
    }

    /// Следующий кадр; `false` — долетел
    pub fn step(&self) -> bool {
        let t = self.since.elapsed().as_secs_f64() / TIME.as_secs_f64();
        if t >= 1.0 {
            return false;
        }
        let (x, y, size, seen) = place(self.from, self.to, t);
        let k = (size * self.scale).max(0.05);
        // Запас под мягкую тень
        let half = ((SIZE + 9.0) * self.scale).ceil() as i32;
        let side = half * 2;
        let [back, ink] = self.look;
        paint(self.host, side, side, |px| {
            for row in 0..side {
                for col in 0..side {
                    let p = ((f64::from(col - half) + 0.5) / k, (f64::from(row - half) + 0.5) / k);
                    let edge = |d: f64| (0.5 - d * k).clamp(0.0, 1.0);
                    let (disc, line) = (edge(p.0.hypot(p.1) - SIZE), edge(arrow(p)));
                    let shade = 0.3 * (1.0 - (p.0.hypot(p.1 - 2.0) - SIZE + 4.0) / 11.0).clamp(0.0, 1.0).powi(2);
                    let a = (disc + shade * (1.0 - disc)) * seen;
                    if a > 0.0 {
                        let mix = |i: usize| ((f64::from(back[i]) * (1.0 - line) + f64::from(ink[i]) * line) * disc * seen).round() as u32;
                        px[(row * side + col) as usize] = ((a * 255.0).round() as u32) << 24 | mix(0) << 16 | mix(1) << 8 | mix(2);
                    }
                }
            }
        });
        let _ = unsafe { SetWindowPos(self.host, Some(HWND_TOP), x.round() as i32 - half, y.round() as i32 - half, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE | SWP_SHOWWINDOW) };
        true
    }
}

impl Drop for Fly {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.host) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flies_from_click_to_button() {
        let (from, to) = ((300.0, 700.0), (1100.0, 20.0));
        let (start, end) = (place(from, to, 0.0), place(from, to, 1.0));
        assert_eq!((start.0, start.1), from);
        assert!((end.0 - to.0).abs() < 0.01 && (end.1 - to.1).abs() < 0.01);
        // Никуда не прыгает: за шестидесятую долю пути — не больше десятой части расстояния
        for i in 0..60 {
            let (a, b) = (place(from, to, f64::from(i) / 60.0), place(from, to, f64::from(i + 1) / 60.0));
            assert!((a.0 - b.0).hypot(a.1 - b.1) < 105.0 && b.0 >= a.0 && b.1 <= a.1);
        }
        assert!(arrow((0.0, 0.0)) < 0.0 && arrow((9.0, -9.0)) > 0.0);
    }
}
