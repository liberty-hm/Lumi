//! Вставки спонсоров в роликах YouTube по меткам SponsorBlock (<https://sponsor.ajay.app>, CC BY-NC-SA 4.0).
//! Серверу уходит только начало хэша: какой именно ролик открыт, он не узнаёт.
use std::sync::mpsc::{Receiver, Sender, channel};

use serde_json::Value;
use tao::event_loop::EventLoopProxy;

const HOME: &str = "https://sponsor.ajay.app/api/skipSegments/";

/// Начало, конец и длина ролика, для которой поставлена метка; 0 — неизвестна
pub type Cut = [f64; 3];

pub struct Skips {
    tx: Sender<(u64, String, Vec<Cut>)>,
    rx: Receiver<(u64, String, Vec<Cut>)>,
}

fn test() -> Option<String> {
    #[cfg(debug_assertions)]
    if let Ok(home) = std::env::var("VIOLET_SKIP") {
        return Some(home);
    }
    None
}

/// Номер ролика, если это страница просмотра
pub fn video(url: &str) -> Option<String> {
    let known = matches!(crate::input::host(url), "youtube.com" | "m.youtube.com" | "music.youtube.com") || test().is_some_and(|t| crate::input::host(&t) == crate::input::host(url));
    let (path, query) = url.split('#').next()?.split_once('?')?;
    let id = query.split('&').find_map(|p| p.strip_prefix("v="))?;
    (known && path.ends_with("/watch") && id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))).then(|| id.to_owned())
}

/// Из ответа берём только наш ролик; пересекающиеся метки сливаем
fn read(v: &Value, video: &str) -> Vec<Cut> {
    let mut all: Vec<Cut> = v.as_array().into_iter().flatten()
        .filter(|one| one["videoID"] == video)
        .filter_map(|one| one["segments"].as_array())
        .flatten()
        .filter(|s| s["category"] == "sponsor" && s["actionType"] == "skip")
        .filter_map(|s| Some([s["segment"][0].as_f64()?, s["segment"][1].as_f64()?, s["videoDuration"].as_f64().unwrap_or(0.0)]))
        .filter(|[a, b, _]| *a >= 0.0 && b - a >= 1.0)
        .collect();
    all.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut out: Vec<Cut> = vec![];
    for c in all {
        match out.last_mut().filter(|l| c[0] <= l[1] && (l[2] - c[2]).abs() < 3.0) {
            Some(l) => l[1] = l[1].max(c[1]),
            None => out.push(c),
        }
    }
    out
}

impl Skips {
    pub fn new() -> Self {
        let (tx, rx) = channel();
        Self { tx, rx }
    }

    /// `net` — можно ли ходить в сеть
    pub fn ask(&self, tab: u64, video: String, net: bool, wake: EventLoopProxy<()>) {
        let Some(home) = test().or_else(|| net.then(|| HOME.to_owned())) else { return };
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let hash: String = crate::crx::sha256(video.as_bytes())[..3].iter().map(|b| format!("{b:02x}")).collect();
            // «Меток нет» сервер говорит ошибкой 404
            let got = crate::crx::get(&format!("{home}{}?category=sponsor&actionType=skip", &hash[..5]), 2 << 20, "application/json").ok();
            let cuts = got.and_then(|d| serde_json::from_slice(&d).ok()).map(|v| read(&v, &video)).unwrap_or_default();
            if !cuts.is_empty() && tx.send((tab, video, cuts)).is_ok() {
                let _ = wake.send_event(());
            }
        });
    }

    pub fn came(&self) -> Vec<(u64, String, Vec<Cut>)> {
        self.rx.try_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn videos() {
        assert_eq!(video("https://www.youtube.com/watch?list=a&v=dQw4w9WgXcQ&t=3#x").as_deref(), Some("dQw4w9WgXcQ"));
        for no in ["https://www.youtube.com/", "https://www.youtube.com/results?v=dQw4w9WgXcQ", "https://youtube.com.evil.com/watch?v=dQw4w9WgXcQ", "https://www.youtube.com/watch?v=short", "https://www.youtube.com/watch?v=dQw4w9Wg\"cQ"] {
            assert_eq!(video(no), None, "{no}");
        }
    }

    #[test]
    fn only_ours_and_merged() {
        let s = |a: f64, b: f64, kind: &str| json!({"segment": [a, b], "category": kind, "actionType": "skip", "videoDuration": 100.0});
        let v = json!([{"videoID": "other", "segments": [s(1.0, 9.0, "sponsor")]}, {"videoID": "mine", "segments": [s(50.0, 60.0, "sponsor"), s(10.0, 20.0, "sponsor"), s(18.0, 25.0, "sponsor"), s(70.0, 80.0, "intro"), s(5.0, 5.2, "sponsor")]}]);
        assert_eq!(read(&v, "mine"), vec![[10.0, 25.0, 100.0], [50.0, 60.0, 100.0]]);
        assert!(read(&json!({"a": 1}), "mine").is_empty());
    }
}
