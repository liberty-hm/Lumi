//! Перевод выделенного через Google Переводчик. Уходит только сам текст: без адреса страницы, входа и cookie.
use serde_json::Value;

const HOME: &str = "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&dt=t&tl=";
/// Сколько букв переводим за раз
pub const MOST: usize = 5000;

#[derive(Debug, PartialEq)]
pub struct Done {
    pub from: String,
    pub to: String,
    pub text: String,
}

pub fn escape(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

fn once(text: &str, to: &str) -> Option<Done> {
    #[allow(unused_mut)]
    let mut home = HOME.to_owned();
    #[cfg(debug_assertions)]
    if let Ok(test) = std::env::var("VIOLET_TRANSLATE") {
        home = test;
    }
    let answer = crate::crx::post(&format!("{home}{to}"), &format!("q={}", escape(text)), 1 << 20, "application/json").ok()?;
    read(&serde_json::from_slice(&answer).ok()?, to)
}

/// Ответ: список кусков [перевод, исходное, …], дальше язык исходного
fn read(v: &Value, to: &str) -> Option<Done> {
    let text: String = v[0].as_array()?.iter().filter_map(|p| p[0].as_str()).collect();
    (!text.trim().is_empty()).then(|| Done { from: v[2].as_str().unwrap_or("").into(), to: to.into(), text })
}

/// Текст уже на нужном языке — переводим с русского на английский, с остальных на русский
pub fn run(text: &str, to: &str, exact: bool) -> Option<Done> {
    let done = once(text, to)?;
    if exact || done.from != to {
        return Some(done);
    }
    once(text, if to == "ru" { "en" } else { "ru" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers() {
        let v = serde_json::json!([[["Привет. ", "Hello. "], ["Мир", "World"], [null, null, "x"]], null, "en"]);
        assert_eq!(read(&v, "ru"), Some(Done { from: "en".into(), to: "ru".into(), text: "Привет. Мир".into() }));
        for bad in [serde_json::json!(null), serde_json::json!([[]]), serde_json::json!({"a": 1})] {
            assert_eq!(read(&bad, "ru"), None);
        }
        assert_eq!(escape("я &=\n"), "%D1%8F%20%26%3D%0A");
    }
}
