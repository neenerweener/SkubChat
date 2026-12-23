# [Download Portable EXE here.](https://github.com/neenerweener/SkubChat/releases/download/v1.0/SkubChat-v1.0-windows-x64.zip)
If you wish to compile the chat yourself follow the steps below

A fast, lightweight F-Chat desktop client built in Rust.

Key Features
• Core Chat: All core functions that F-chat 3.0 has.  
• Custom chat themes, you can easily create your own and share it with anyone using this client.  
• Turn emoticons off or make them bigger  
• Background support, all common image types, gif, webm and mp4 support. (Can be muted if it plays audio)  
• In app profile viewer  
• Friends are displayed separatly with a ♥ emoji, Bookmarks with a star emoji  

System Requirements
• Can probably run on a rock as long as it has 256mb of free ram.

If you want to compile it yourself you have to 
• Rust (1.77+) — install from rustup.rs
Quick Start

1. Download the code:
```bash
git clone https://github.com/neenerweener/SkubChat.git
cd SkubChat
```
2. Run the app:
```bash
cargo run
```
3. Build a standalone .exe (optional):
```bash
cargo build --release
```
(The finished app will be saved at `target/release/SkubChat.exe`.)

Where Data is Saved

• Standard Mode: Saved in `%APPDATA%\SkubChat` (includes login info, settings, and chat logs).
• Portable Mode: Create a folder named `skubchat-data` in the same folder as the `.exe` to store all your settings and logs locally instead.
