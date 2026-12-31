//! Собирает интерфейс (TypeScript -> один HTML) и кладёт загрузчик WebView2 рядом с exe.
use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=ui");
    println!("cargo:rerun-if-changed=vendor");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let ok = Command::new("node")
        .args(["--no-warnings", "ui/build.mjs"])
        .arg(&out)
        .status()
        .expect("для сборки интерфейса нужен Node.js 22.13+")
        .success();
    assert!(ok, "не удалось собрать интерфейс");
    // Значок, сведения о версии и манифест: без него Windows не даёт дочерним окнам прозрачность, а она нужна для плавной смены страниц
    let res = out.join("manifest.o");
    let icon = fs::read("vendor/lumi.ico").unwrap();
    for (bin, about) in [("lumi", "Lumi"), ("lumi-setup", "Установка Lumi")] {
        let res = res.with_file_name(format!("{bin}.o"));
        fs::write(&res, resources(&icon, about, bin)).unwrap();
        println!("cargo:rustc-link-arg-bin={bin}={}", res.display());
    }
    println!("cargo:rerun-if-changed=build.rs");
    // Папка профиля (target/release) — та, внутри которой лежит build/
    let build = out.ancestors().find(|p| p.file_name().is_some_and(|n| n == "build")).unwrap();
    let profile = build.parent().unwrap();
    // Если браузер сейчас запущен, файл занят; одинаковый и не нужно перезаписывать
    let (from, to) = ("vendor/WebView2Loader.dll", profile.join("WebView2Loader.dll"));
    if fs::read(from).unwrap() != fs::read(&to).unwrap_or_default() {
        fs::copy(from, to).unwrap();
    }
}

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0"><compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility><trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo></assembly>
"#;

fn resources(ico: &[u8], about: &str, name: &str) -> Vec<u8> {
    let word = |at: usize| u16::from_le_bytes([ico[at], ico[at + 1]]) as usize;
    let long = |at: usize| word(at) | word(at + 2) << 16;
    // Группа — тот же заголовок .ico, но вместо места картинки её номер
    let (count, mut group, mut list) = (word(4), ico[..6].to_vec(), vec![]);
    for i in 0..count {
        let at = 6 + 16 * i;
        group.extend(&ico[at..at + 12]);
        group.extend((i as u16 + 1).to_le_bytes());
        list.push((3, i as u32 + 1, ico[long(at + 12)..][..long(at + 8)].to_vec()));
    }
    list.push((14, 1, group));
    list.push((16, 1, version(about, name)));
    list.push((24, 1, MANIFEST.as_bytes().to_vec()));
    coff(&list)
}

/// Сведения о версии: имя программы в диспетчере задач и в свойствах файла
fn version(about: &str, name: &str) -> Vec<u8> {
    fn block(key: &str, value: &[u8], len: usize, text: bool, inner: &[Vec<u8>]) -> Vec<u8> {
        let mut b = vec![0, 0];
        b.extend((len as u16).to_le_bytes());
        b.extend((text as u16).to_le_bytes());
        b.extend(key.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        for part in std::iter::once(value).chain(inner.iter().map(|v| &v[..])) {
            b.resize(b.len().next_multiple_of(4), 0);
            b.extend(part);
        }
        let n = b.len() as u16;
        b[..2].copy_from_slice(&n.to_le_bytes());
        b
    }
    let num = |k: &str| env::var(format!("CARGO_PKG_VERSION_{k}")).unwrap().parse::<u32>().unwrap();
    let (high, low) = (num("MAJOR") << 16 | num("MINOR"), num("PATCH") << 16);
    let fixed: Vec<u8> = [0xFEEF_04BD, 0x1_0000, high, low, high, low, 0x3F, 0, 0x4_0004, 1, 0, 0, 0].iter().flat_map(|n: &u32| n.to_le_bytes()).collect();
    let ver = env::var("CARGO_PKG_VERSION").unwrap();
    let file = format!("{name}.exe");
    let texts: Vec<_> = [("CompanyName", "Lumi"), ("FileDescription", about), ("FileVersion", &ver), ("InternalName", name), ("OriginalFilename", &file), ("ProductName", "Lumi"), ("ProductVersion", &ver)]
        .iter()
        .map(|(k, v)| {
            let v: Vec<u16> = v.encode_utf16().chain([0]).collect();
            block(k, &v.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<_>>(), v.len(), true, &[])
        })
        .collect();
    let table = block("041904B0", &[], 0, true, &texts);
    let info = block("StringFileInfo", &[], 0, true, &[table]);
    let lang = block("VarFileInfo", &[], 0, true, &[block("Translation", &[0x19, 4, 0xB0, 4], 4, false, &[])]);
    block("VS_VERSION_INFO", &fixed, fixed.len(), false, &[info, lang])
}

/// Объектный файл COFF с ресурсами (вид, номер, данные), упорядоченными по виду: компилятора ресурсов в GNU-наборе Rust нет
fn coff(list: &[(u32, u32, Vec<u8>)]) -> Vec<u8> {
    let mut kinds: Vec<(u32, usize)> = vec![];
    for (kind, ..) in list {
        match kinds.last_mut() {
            Some(k) if k.0 == *kind => k.1 += 1,
            _ => kinds.push((*kind, 1)),
        }
    }
    // Три уровня каталога: виды, номера, язык. За ними описания данных и сами данные
    let ids = 16 + 8 * kinds.len();
    let langs = ids + kinds.iter().map(|k| 16 + 8 * k.1).sum::<usize>();
    let about = langs + 24 * list.len();
    let mut data = about + 16 * list.len();
    let mut sec: Vec<u8> = vec![];
    let put = |sec: &mut Vec<u8>, list: &[usize]| list.iter().for_each(|n| sec.extend((*n as u32).to_le_bytes()));
    put(&mut sec, &[0, 0, 0, kinds.len() << 16]);
    let mut at = ids;
    for (kind, n) in &kinds {
        put(&mut sec, &[*kind as usize, at | 1 << 31]);
        at += 16 + 8 * n;
    }
    let mut i = 0;
    for (_, n) in &kinds {
        put(&mut sec, &[0, 0, 0, n << 16]);
        for _ in 0..*n {
            put(&mut sec, &[list[i].1 as usize, (langs + 24 * i) | 1 << 31]);
            i += 1;
        }
    }
    for i in 0..list.len() {
        put(&mut sec, &[0, 0, 0, 1 << 16, 1033, about + 16 * i]);
    }
    // Адрес данных подставит компоновщик
    for (.., d) in list {
        put(&mut sec, &[data, d.len(), 0, 0]);
        data += d.len().next_multiple_of(8);
    }
    for (.., d) in list {
        sec.extend(d);
        sec.resize(sec.len() + d.len().next_multiple_of(8) - d.len(), 0);
    }
    let (size, fixes) = (sec.len() as u32, list.len() as u32);
    let mut o: Vec<u8> = vec![];
    // Заголовок: x86-64, одна секция, один символ
    o.extend([0x64, 0x86, 1, 0]);
    [0, 60 + size + 10 * fixes, 1, 0].iter().for_each(|n: &u32| o.extend(n.to_le_bytes()));
    o.extend(b".rsrc\0\0\0");
    [0, 0, size, 60, 60 + size, 0, fixes, 0x4030_0040].iter().for_each(|n: &u32| o.extend(n.to_le_bytes()));
    o.extend(&sec);
    // Правки адресов данных: ADDR32NB относительно начала секции
    for i in 0..list.len() {
        o.extend(((about + 16 * i) as u32).to_le_bytes());
        o.extend(0u32.to_le_bytes());
        o.extend(3u16.to_le_bytes());
    }
    o.extend(b".rsrc\0\0\0");
    o.extend(0u32.to_le_bytes());
    o.extend([1, 0, 0, 0, 3, 0]);
    o.extend(4u32.to_le_bytes());
    o
}
