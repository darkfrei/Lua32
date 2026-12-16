@echo off
rem runs a cartridge folder in the console emulator in the browser; drop a folder on this file (needs rust)
cd /d "%~dp0"
cargo run --release --features std --bin lua32 -- emu "%~1"
pause
