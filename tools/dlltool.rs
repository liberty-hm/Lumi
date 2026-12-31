//! Замена dlltool для GNU-набора Rust. Штатному dlltool нужен ассемблер `as`, которого в наборе нет,
//! поэтому библиотеки импорта делает LLVM-линкер из того же набора.
use std::{env, fs, process::{Command, exit}};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let value = |flag: &str| {
        let i = args.iter().position(|a| a == flag).unwrap_or_else(|| panic!("dlltool: нет аргумента {flag}"));
        args[i + 1].clone()
    };
    let lld = env::var("VIOLET_LLD").expect("запускайте сборку через cargo.ps1");
    // rustc передаёт имя DLL только ключом -D, а LLVM берёт его из строки LIBRARY
    let def = value("-d");
    let body = fs::read_to_string(&def).expect("dlltool: не читается def-файл");
    let exports = &body[body.find("EXPORTS").expect("dlltool: в def-файле нет EXPORTS")..];
    fs::write(&def, format!("LIBRARY \"{}\"\n{exports}", value("-D"))).expect("dlltool: не пишется def-файл");
    let status = Command::new(lld)
        .args(["-flavor", "link", "/lib", "/nologo", "/machine:x64"])
        .arg(format!("/def:{}", def))
        .arg(format!("/out:{}", value("-l")))
        .status()
        .expect("dlltool: не запустился rust-lld");
    exit(status.code().unwrap_or(1));
}
