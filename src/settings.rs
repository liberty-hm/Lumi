//! Настройки: значения по умолчанию, проверка и хранение одной строкой JSON.
use serde_json::{Map, Value, json};

/// Темы из ui/themes.css
const DARK: [&str; 11] = ["violet", "aurora", "neon", "ember", "abyss", "cherry", "onyx", "midnight", "forest", "rose", "graphite"];
const LIGHT: [&str; 5] = ["light", "cream", "sakura", "sky", "matcha"];

pub struct Settings(Map<String, Value>);

fn defaults() -> Map<String, Value> {
    let v = json!({
        "theme": "violet", "accent": "", "glass": 88, "wallpaper": "doodles", "wall": 80, "bar": true, "motion": true, "sites": true, "pages": "auto", "ads": true, "guard": true, "cookies": true, "skips": true, "float": true, "beat": true, "tunes": {},
        "dark": "off", "dark_bright": 100, "dark_contrast": 100, "dark_sepia": 0,
        "engine": "google", "restore": true, "history": true, "sleep": 5, "tracking": "balanced", "update": true, "passwords": true, "translate": "ru",
    });
    let Value::Object(m) = v else { unreachable!() };
    m
}

fn color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// Тонкая настройка одной темы (ui/tune.ts)
fn tuned(t: &Value) -> bool {
    t.as_object().is_some_and(|m| m.iter().all(|(k, v)| {
        let within = |a: i64, b: i64| v.as_i64().is_some_and(|n| (a..=b).contains(&n));
        match k.as_str() {
            "hue" => within(0, 359),
            "sat" | "deep" => within(-100, 100),
            "glow" | "ink" => within(0, 100),
            "two" => v.as_str().is_some_and(color),
            _ => false,
        }
    }))
}

fn valid(key: &str, v: &Value) -> bool {
    let one_of = |list: &[&str]| v.as_str().is_some_and(|s| list.contains(&s));
    let within = |a: u64, b: u64| v.as_u64().is_some_and(|n| (a..=b).contains(&n));
    match key {
        "theme" => one_of(&DARK) || one_of(&LIGHT),
        "accent" => v.as_str().is_some_and(|s| s.is_empty() || color(s)),
        "tunes" => v.as_object().is_some_and(|m| m.iter().all(|(id, t)| (DARK.contains(&id.as_str()) || LIGHT.contains(&id.as_str())) && tuned(t))),
        "glass" => within(60, 100),
        "wallpaper" => one_of(&["doodles", "cats", "space", "garden", "waves", "peaks", "shapes", "glow", "none"]),
        "wall" => within(20, 100),
        "sleep" => within(0, 240),
        "pages" => one_of(&["auto", "light", "dark"]),
        "dark" => one_of(&["off", "on", "auto"]),
        "dark_bright" | "dark_contrast" => within(50, 150),
        "dark_sepia" => within(0, 100),
        "engine" => crate::input::ENGINES.iter().any(|(id, _)| Some(*id) == v.as_str()),
        "translate" => one_of(&["ru", "uk", "en"]),
        "tracking" => one_of(&["none", "basic", "balanced", "strict"]),
        "passwords" | "update" | "ads" | "guard" | "cookies" | "skips" | "float" | "beat" | "bar" | "motion" | "sites" | "restore" | "history" => v.is_boolean(),
        _ => false,
    }
}

impl Settings {
    /// Незнакомые и испорченные значения заменяются значениями по умолчанию
    pub fn parse(saved: Option<&str>) -> Self {
        let mut s = Settings(defaults());
        if let Some(Ok(Value::Object(m))) = saved.map(serde_json::from_str) {
            for (k, v) in m {
                s.set(&k, v);
            }
        }
        s
    }
    pub fn set(&mut self, key: &str, v: Value) -> bool {
        let ok = valid(key, &v);
        if ok {
            self.0.insert(key.into(), v);
        }
        ok
    }
    /// Светлая ли тема: от этого зависит рамка окна Windows
    pub fn light(&self) -> bool {
        LIGHT.contains(&self.str("theme"))
    }
    pub fn str(&self, key: &str) -> &str {
        self.0[key].as_str().unwrap_or("")
    }
    pub fn on(&self, key: &str) -> bool {
        self.0[key] == true
    }
    pub fn num(&self, key: &str) -> u64 {
        self.0[key].as_u64().unwrap_or(0)
    }
    pub fn json(&self) -> Value {
        Value::Object(self.0.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid_and_junk_is_dropped() {
        assert!(defaults().iter().all(|(k, v)| valid(k, v)));
        let s = Settings::parse(Some(r##"{"theme":"nope","accent":"red;}","glass":5,"sleep":15,"evil":1,"motion":"yes"}"##));
        assert_eq!((s.str("theme"), s.str("accent"), s.num("glass"), s.num("sleep"), s.on("motion")), ("violet", "", 88, 15, true));
        assert!(s.json().get("evil").is_none());
        assert_eq!(Settings::parse(Some("мусор")).num("glass"), 88);
        assert!(!Settings::parse(None).set("accent", json!("#я2345")));
        let mut s = Settings::parse(None);
        assert!(s.set("tunes", json!({"neon": {"hue": 200, "sat": -40, "two": "#aabbcc"}})) && s.set("tunes", json!({})));
        for bad in [json!({"nope": {}}), json!({"neon": {"hue": 400}}), json!({"neon": {"two": "red;}"}}), json!({"neon": {"evil": 1}}), json!([])] {
            assert!(!s.set("tunes", bad));
        }
    }

    #[test]
    fn every_theme_is_drawn() {
        let css = include_str!("../ui/themes.css");
        for id in DARK.iter().chain(&LIGHT) {
            let at = css.find(&format!("[data-theme={id}] {{")).unwrap_or_else(|| panic!("нет темы {id}"));
            let body = &css[at..at + css[at..].find('}').unwrap()];
            // Дуги углов меню рисует rim.rs, а он понимает только запись rgb(r g b)
            assert!(body.contains("--popline: rgb("), "{id}");
        }
    }
}
