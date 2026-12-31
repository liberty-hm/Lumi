# Запускает cargo со всем нужным для GNU-набора Rust: .\cargo.ps1 build --release
Push-Location $PSScriptRoot
try {
    $bin = "$(rustc --print sysroot)\lib\rustlib\x86_64-pc-windows-gnu\bin"
    $env:VIOLET_LLD = "$bin\rust-lld.exe"
    if (-not (Test-Path target\tools\dlltool.exe)) {
        New-Item -ItemType Directory -Force target\tools | Out-Null
        rustc --edition 2024 -O tools\dlltool.rs -o target\tools\dlltool.exe
        if ($LASTEXITCODE) { exit $LASTEXITCODE }
    }
    $env:PATH = "$PSScriptRoot\target\tools;$PSScriptRoot\vendor;$env:PATH"
    # Обычный ld неверно склеивает библиотеки импорта LLVM, и программа падает; ld.lld делает это правильно
    $env:CARGO_ENCODED_RUSTFLAGS = "-Clinker=rust-lld", "-Clinker-flavor=ld.lld" -join [char]0x1f
    # В готовом файле не должно быть путей этого компьютера: в них имя пользователя
    if ($args -contains '--release') {
        $env:CARGO_ENCODED_RUSTFLAGS += [char]0x1f + "--remap-path-prefix=$env:USERPROFILE\.cargo=cargo" + [char]0x1f + "--remap-path-prefix=$PSScriptRoot=lumi"
    }
    cargo @args
    exit $LASTEXITCODE
} finally { Pop-Location }
