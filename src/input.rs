//! Превращает введённый текст в адрес или поисковый запрос.

pub const ENGINES: [(&str, &str); 4] = [
    ("google", "https://www.google.com/search?q="),
    ("yandex", "https://yandex.ru/search/?text="),
    ("duckduckgo", "https://duckduckgo.com/?q="),
    ("bing", "https://www.bing.com/search?q="),
];

pub fn resolve(text: &str, engine: &str) -> String {
    let t = text.trim();
    let search = ENGINES.iter().find(|(id, _)| *id == engine).unwrap_or(&ENGINES[0]).1;
    as_url(t).unwrap_or_else(|| format!("{search}{}", encode(t)))
}

/// Адрес или файл, который передала другая программа
pub fn outside(arg: &str, engine: &str) -> String {
    let path = std::path::Path::new(arg);
    if path.is_absolute() && path.is_file() {
        // Знаки, у которых в адресе свой смысл, кодируем
        let p: String = arg.replace('\\', "/").chars().map(|c| match c { '%' => "%25".into(), '#' => "%23".into(), '?' => "%3F".into(), ' ' => "%20".into(), c => c.to_string() }).collect();
        return format!("file:///{p}");
    }
    resolve(arg, engine)
}

pub fn as_url(t: &str) -> Option<String> {
    let lower = t.to_lowercase();
    if ["http://", "https://", "file://"].iter().any(|s| lower.starts_with(s) && t.len() > s.len())
        || lower == "about:blank"
    {
        return Some(t.replace(' ', "%20"));
    }
    if t.is_empty() || t.contains(char::is_whitespace) {
        return None;
    }
    let authority = t.split(['/', '?', '#']).next()?;
    let (host, port) = match authority.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    if port.is_some_and(|p| p.parse::<u16>().is_err()) {
        return None;
    }
    if host.eq_ignore_ascii_case("localhost") || host.parse::<std::net::Ipv4Addr>().is_ok() {
        return Some(format!("http://{t}"));
    }
    let labels: Vec<&str> = host.split('.').collect();
    let tld = labels.last()?;
    let valid = labels.len() > 1
        && labels.iter().all(|l| !l.is_empty() && l.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_'))
        && tld.chars().count() > 1
        && (tld.starts_with("xn--") || tld.chars().all(char::is_alphabetic));
    valid.then(|| format!("https://{t}"))
}

/// Сайт, которому принадлежит адрес: без www, с портом
pub fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    host.strip_prefix("www.").unwrap_or(host)
}

/// Страница с результатами поиска: в частых сайтах ей не место
pub fn is_search(url: &str) -> bool {
    let h = host(url);
    let path = url.split_once("://").and_then(|(_, r)| r.find('/').map(|i| &r[i..])).unwrap_or("");
    let on = |name: &str| h.split('.').any(|l| l == name);
    match path.split(['?', '#']).next().unwrap_or("") {
        "/search" | "/search/" => on("google") || on("yandex") || on("ya") || on("bing"),
        "/" => on("duckduckgo") && path.contains("q="),
        _ => false,
    }
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        for (i, o) in [
            ("example.com", "https://example.com"),
            ("Example.com/a?b=c d", ""),
            ("https://a.b/c", "https://a.b/c"),
            ("localhost:3000/x", "http://localhost:3000/x"),
            ("127.0.0.1", "http://127.0.0.1"),
            ("президент.рф", "https://президент.рф"),
            ("1.5", ""),
            ("rust", ""),
            ("std::vec", ""),
            ("me@example.com", ""),
            ("medium.com/@me", "https://medium.com/@me"),
            ("javascript:alert(1)", ""),
            ("https://", ""),
            ("a..b", ""),
        ] {
            assert_eq!(as_url(i).unwrap_or_default(), o, "{i}");
        }
    }

    #[test]
    fn sites() {
        assert_eq!([host("https://www.a.com/x"), host("http://localhost:80/?q"), host("https://b.org")], ["a.com", "localhost:80", "b.org"]);
        for (_, url) in ENGINES {
            assert!(is_search(&format!("{url}rust")), "{url}");
        }
        for url in ["https://www.google.com/", "https://maps.google.com/maps?q=1", "https://duckduckgo.com/", "https://github.com/search?q=a"] {
            assert!(!is_search(url), "{url}");
        }
    }

    #[test]
    fn search() {
        assert_eq!(resolve("c++ да", "yandex"), "https://yandex.ru/search/?text=c%2B%2B+%D0%B4%D0%B0");
        assert_eq!(resolve("a", "?"), "https://www.google.com/search?q=a");
    }
}
