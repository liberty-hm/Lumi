//! Гладкие углы у меню, подсказок и сообщений над сайтом.
//!
//! Они нарисованы под страницей и видны сквозь вырез, а граница выреза проходит только по целым пикселям. Поэтому в вырез
//! попадают лишь пиксели, закрытые окошком целиком, а закрытые частично — дуги углов — рисует поверх страницы это окно.

use windows::Win32::{
    Foundation::{COLORREF, HWND, POINT, SIZE},
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::*,
};
use windows::core::PCWSTR;

/// Радиус, который помещается: у раскрывающегося окошка высота растёт с нуля
pub fn radius(r: i32, w: i32, h: i32) -> i32 {
    r.min(w / 2).min(h / 2).max(0)
}

/// Какая часть пикселя лежит внутри угла; `x` и `y` считаются от краёв окошка
fn cover(r: i32, x: i32, y: i32) -> f64 {
    let far = |v: i32| f64::from(r) - f64::from(v) - 0.5;
    (f64::from(r) - far(x).hypot(far(y)) + 0.5).clamp(0.0, 1.0)
}

/// Сколько пикселей с края строки угла закрыто не целиком
pub fn inset(r: i32, row: i32) -> i32 {
    (0..r).find(|&x| cover(r, x, row) >= 1.0).unwrap_or(r)
}

/// Цвет рамки из темы, записанный как `rgb(74 66 108)`
pub fn color(css: &str) -> [u8; 3] {
    let mut n = css.split(|c: char| !c.is_ascii_digit()).filter_map(|v| v.parse().ok());
    [n.next(), n.next(), n.next()].map(|v| v.unwrap_or(80))
}

pub struct Rim {
    pub key: String,
    host: HWND,
    /// Что уже нарисовано: ширина, высота, срез сверху и цвет
    drawn: Option<(i32, i32, i32, [u8; 3])>,
}

impl Rim {
    pub fn new(key: &str, parent: HWND, class: PCWSTR) -> Option<Self> {
        // WS_EX_TRANSPARENT: щелчки проходят насквозь
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
        let host = unsafe { CreateWindowExW(style, class, PCWSTR::null(), WS_CHILD | WS_CLIPSIBLINGS, 0, 0, 1, 1, Some(parent), None, None, None) };
        Some(Self { key: key.into(), host: host.ok()?, drawn: None })
    }

    /// Ставит дуги вокруг окошка. Выше `top` страницы нет: там углы рисует сам интерфейс
    pub fn put(&mut self, [x, y, w, h]: [i32; 4], r: i32, top: i32, color: [u8; 3]) {
        let look = (w, h, (top - y).max(0), color);
        if self.drawn != Some(look) && self.draw(look, radius(r, w, h)).is_some() {
            self.drawn = Some(look);
        }
        let _ = unsafe { SetWindowPos(self.host, Some(HWND_TOP), x, y, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE | SWP_SHOWWINDOW) };
    }

    fn draw(&self, (w, h, skip, color): (i32, i32, i32, [u8; 3]), r: i32) -> Option<()> {
        paint(self.host, w, h, |px| {
            for row in 0..r {
                for col in 0..inset(r, row) {
                    let a = cover(r, col, row);
                    let [red, green, blue] = color.map(|c| (f64::from(c) * a).round() as u32);
                    let v = ((a * 255.0).round() as u32) << 24 | red << 16 | green << 8 | blue;
                    for line in [row, h - 1 - row].into_iter().filter(|&l| l >= skip) {
                        px[(line * w + col) as usize] = v;
                        px[(line * w + w - 1 - col) as usize] = v;
                    }
                }
            }
        })
    }
}

/// Рисует содержимое прозрачного окошка: `fill` получает пустую картинку `w` на `h`, цвета в ней уже умножены на непрозрачность
pub fn paint(host: HWND, w: i32, h: i32, fill: impl FnOnce(&mut [u32])) -> Option<()> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
        ..Default::default()
    };
    unsafe {
        let dc = CreateCompatibleDC(None);
        let mut bits = std::ptr::null_mut();
        let done = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok().and_then(|bmp| {
            // Новая картинка уже заполнена нулями, то есть прозрачна
            fill(std::slice::from_raw_parts_mut(bits.cast::<u32>(), (w * h) as usize));
            let old = SelectObject(dc, bmp.into());
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            let (size, from) = (SIZE { cx: w, cy: h }, POINT::default());
            let done = UpdateLayeredWindow(host, None, None, Some(&size), Some(dc), Some(&from), COLORREF(0), Some(&blend), ULW_ALPHA).ok();
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
            done
        });
        let _ = DeleteDC(dc);
        done
    }
}

impl Drop for Rim {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.host) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corner_is_smooth_and_symmetric() {
        for r in [8, 16, 20, 24, 32] {
            for a in 0..r {
                assert!(inset(r, a) >= inset(r, (a + 1).min(r - 1)));
                for b in 0..r {
                    assert_eq!(cover(r, a, b), cover(r, b, a));
                }
            }
            // Дуга начинается ровно от прямого края
            assert!(cover(r, r - 1, 0) > 0.9);
        }
        assert_eq!(color("rgb(74 66 108)"), [74, 66, 108]);
        assert_eq!((radius(16, 250, 10), radius(16, 250, 200)), (5, 16));
    }
}
