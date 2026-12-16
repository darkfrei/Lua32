@echo off
rem runs a Lua file with Lua32; drop a .lua file on this file (needs rust)
cd /d "%~dp0"
cargo run --release --features std --bin lua32 -- run "%~1"
pause
