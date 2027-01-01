//! Сколько памяти и процессора занимает каждая вкладка. Движок говорит, в каком процессе какие страницы живут,
//! а Windows — сколько этот процесс потребляет.
use std::{collections::HashMap, time::Instant};

use serde_json::{Value, json};
use webview2_com::{GetProcessExtendedInfosCompletedHandler, Microsoft::Web::WebView2::Win32::*};
use windows::{
    Win32::{
        Foundation::{CloseHandle, FILETIME, HANDLE},
        System::{ProcessStatus::*, Threading::*},
    },
    core::{Interface, Result},
};

use crate::webview::{Bus, Ev, flag, text};

/// Процесс движка и страницы, ради которых он работает: номер главной рамки и её адрес
pub struct Proc {
    pid: u32,
    kind: COREWEBVIEW2_PROCESS_KIND,
    tops: Vec<(u32, String)>,
}

/// Спрашивает движок; ответ придёт событием `Ev::Procs`
pub fn ask(env: &ICoreWebView2Environment, bus: &Bus) -> Result<()> {
    let bus = bus.clone();
    let done = GetProcessExtendedInfosCompletedHandler::create(Box::new(move |r, list| {
        bus.send(Ev::Procs(r.ok().and(list).and_then(|l| read(&l).ok()).unwrap_or_default()));
        Ok(())
    }));
    unsafe { env.cast::<ICoreWebView2Environment13>()?.GetProcessExtendedInfos(&done) }
}

fn read(list: &ICoreWebView2ProcessExtendedInfoCollection) -> Result<Vec<Proc>> {
    let mut out = vec![];
    unsafe {
        let mut n = 0;
        list.Count(&mut n)?;
        for i in 0..n {
            let one = list.GetValueAtIndex(i)?;
            let info = one.ProcessInfo()?;
            let (mut pid, mut kind) = (0, Default::default());
            info.ProcessId(&mut pid)?;
            info.Kind(&mut kind)?;
            let mut tops: Vec<(u32, String)> = vec![];
            if let Ok(frames) = one.AssociatedFrameInfos().and_then(|f| f.GetIterator()) {
                while flag(|p| frames.HasCurrent(p)) {
                    if let Ok(top) = frames.GetCurrent().and_then(|f| top(f).cast::<ICoreWebView2FrameInfo2>()) {
                        let mut id = 0;
                        top.FrameId(&mut id)?;
                        if !tops.iter().any(|t| t.0 == id) {
                            tops.push((id, text(|p| top.Source(p))));
                        }
                    }
                    let mut more = Default::default();
                    frames.MoveNext(&mut more)?;
                    if !more.as_bool() {
                        break;
                    }
                }
            }
            out.push(Proc { pid: pid as u32, kind, tops });
        }
    }
    Ok(out)
}

/// Страница, в которую вложена эта рамка
fn top(mut f: ICoreWebView2FrameInfo) -> ICoreWebView2FrameInfo {
    while let Ok(up) = f.cast::<ICoreWebView2FrameInfo2>().and_then(|f| unsafe { f.ParentFrameInfo() }) {
        f = up;
    }
    f
}

pub fn frame_id(web: &ICoreWebView2) -> Option<u32> {
    let mut id = 0;
    unsafe { web.cast::<ICoreWebView2_20>().ok()?.FrameId(&mut id).ok()? };
    Some(id)
}

/// Память в байтах и доля процессора в процентах от всего компьютера
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Use {
    pub mem: f64,
    pub cpu: f64,
}

impl Use {
    fn add(&mut self, o: Use, share: f64) {
        self.mem += o.mem * share;
        self.cpu += o.cpu * share;
    }
}

/// Помнит прошлый замер: нагрузка — это разница между двумя
#[derive(Default)]
pub struct Meter {
    last: HashMap<u32, (u64, Instant)>,
}

impl Meter {
    fn look(&mut self, pid: u32) -> Option<Use> {
        let p = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()? };
        let seen = measure(p);
        let _ = unsafe { CloseHandle(p) };
        let ((mem, busy), now) = (seen?, Instant::now());
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let cpu = self.last.insert(pid, (busy, now)).map_or(0.0, |(was, at)| {
            let spent = now.duration_since(at).as_secs_f64();
            if spent > 0.05 { busy.saturating_sub(was) as f64 / 1e7 / spent / cores * 100.0 } else { 0.0 }
        });
        Some(Use { mem, cpu: cpu.min(100.0) })
    }

    /// Складывает процессы по вкладкам; `tabs` — вкладка и главная рамка её страницы, `tools` — рамки кода страниц, `shell` — окна самого Lumi
    pub fn sum(&mut self, procs: &[Proc], tabs: &[(u64, u32)], shell: &[u32]) -> Value {
        self.last.retain(|pid, _| *pid == std::process::id() || procs.iter().any(|p| p.pid == *pid));
        let mut seen: Vec<(Use, &Proc)> = procs.iter().filter_map(|p| Some((self.look(p.pid)?, p))).collect();
        let me = Proc { pid: std::process::id(), kind: COREWEBVIEW2_PROCESS_KIND_BROWSER, tops: vec![] };
        if let Some(own) = self.look(me.pid) {
            seen.push((own, &me));
        }
        share(&seen, tabs, shell)
    }
}

/// Занятая только этим процессом память и время процессора в сотнях наносекунд
fn measure(p: HANDLE) -> Option<(f64, u64)> {
    unsafe {
        let mut m = PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
        // То же число, что и в диспетчере Windows. Старые выпуски Windows 10 его не знают
        let mem = if GetProcessMemoryInfo(p, (&raw mut m).cast(), m.cb).is_ok() && m.PrivateWorkingSetSize > 0 {
            m.PrivateWorkingSetSize
        } else {
            let mut m = PROCESS_MEMORY_COUNTERS_EX { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
            GetProcessMemoryInfo(p, (&raw mut m).cast(), m.cb).ok()?;
            m.PrivateUsage
        };
        let [mut a, mut b, mut core, mut user] = [FILETIME::default(); 4];
        GetProcessTimes(p, &mut a, &mut b, &mut core, &mut user).ok()?;
        let n = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
        Some((mem as f64, n(core) + n(user)))
    }
}

fn share(seen: &[(Use, &Proc)], tabs: &[(u64, u32)], shell: &[u32]) -> Value {
    let (mut by, mut rest, mut total) = (HashMap::<u64, (Use, bool)>::new(), HashMap::<&str, Use>::new(), Use::default());
    for (u, p) in seen {
        total.add(*u, 1.0);
        let mut own: Vec<u64> = p.tops.iter().filter_map(|t| tabs.iter().find(|x| x.1 == t.0)).map(|x| x.0).collect();
        own.sort_unstable();
        own.dedup();
        // Один процесс на несколько вкладок: поделить точнее не может и сам движок
        for id in &own {
            let one = by.entry(*id).or_default();
            one.0.add(*u, 1.0 / own.len() as f64);
            one.1 |= own.len() > 1;
        }
        if own.is_empty() {
            let from = |s: &str| p.tops.iter().any(|t| t.1.starts_with(s));
            let key = match p.kind {
                COREWEBVIEW2_PROCESS_KIND_GPU => "gpu",
                COREWEBVIEW2_PROCESS_KIND_BROWSER => "core",
                COREWEBVIEW2_PROCESS_KIND_RENDERER if p.tops.iter().any(|t| shell.contains(&t.0)) => "core",
                COREWEBVIEW2_PROCESS_KIND_RENDERER if from("chrome-extension:") => "ext",
                COREWEBVIEW2_PROCESS_KIND_RENDERER => "spare",
                _ => "help",
            };
            rest.entry(key).or_default().add(*u, 1.0);
        }
    }
    let pair = |u: &Use| json!([u.mem.round(), (u.cpu * 10.0).round() / 10.0]);
    json!({
        "tabs": by.iter().map(|(id, (u, both))| json!({"id": id, "use": pair(u), "both": both})).collect::<Vec<_>>(),
        "rest": rest.iter().map(|(k, u)| (k.to_string(), pair(u))).collect::<serde_json::Map<_, _>>(),
        "total": pair(&total),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_processes_between_tabs() {
        let p = |kind, tops: &[(u32, &str)]| Proc { pid: 0, kind, tops: tops.iter().map(|t| (t.0, t.1.into())).collect() };
        let r = COREWEBVIEW2_PROCESS_KIND_RENDERER;
        let list = [p(r, &[(5, "https://a")]), p(r, &[(5, "https://a"), (6, "https://b")]), p(r, &[(9, "data:")]), p(r, &[(7, "chrome-extension://x")]), p(COREWEBVIEW2_PROCESS_KIND_GPU, &[])];
        let seen: Vec<_> = list.iter().map(|p| (Use { mem: 100.0, cpu: 2.0 }, p)).collect();
        let v = share(&seen, &[(1, 5), (2, 6)], &[9]);
        let tab = |id: u64| v["tabs"].as_array().unwrap().iter().find(|t| t["id"] == id).unwrap().clone();
        assert_eq!((tab(1)["use"].clone(), tab(2)["use"].clone()), (json!([150.0, 3.0]), json!([50.0, 1.0])));
        assert_eq!(tab(2)["both"], true);
        assert_eq!(v["total"], json!([500.0, 10.0]));
        assert_eq!(v["rest"], json!({"core": [100.0, 2.0], "ext": [100.0, 2.0], "gpu": [100.0, 2.0]}));
    }

    #[test]
    fn measures_itself() {
        let mut m = Meter::default();
        assert!(m.look(std::process::id()).is_some_and(|u| u.mem > 100_000.0 && u.cpu == 0.0));
    }
}
