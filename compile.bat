@echo off
rem translates a Lua file into bytecode (file.l32 next to it); drop a .lua file on this file (needs rust)
cd /d "%~dp0"
cargo run --release --features std --bin lua32 -- compile "%~1"
pause
