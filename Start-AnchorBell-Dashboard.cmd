@echo off
setlocal
cd /d "%~dp0"
if exist "bin\anchorbell_dashboard.exe" (
  "bin\anchorbell_dashboard.exe" --open-browser
) else (
  where cargo >nul 2>nul || (echo Install the Rust toolchain from https://rustup.rs/ and reopen this launcher. & exit /b 1)
  cargo build --release --locked --bin anchorbell_dashboard --bin anchorbell_live --bin anchorbell_simulation --bin anchorbell_backtest
  if errorlevel 1 exit /b 1
  cargo run --release --locked --bin anchorbell_dashboard -- --open-browser
)
