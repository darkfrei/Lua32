@echo off
rem runs all tests of lua32 (needs rust)
cd /d "%~dp0"
cargo test --release --features std
pause
