# Skub-Chat (Pure Rust)

A lightweight, pure-Rust **F-Chat** desktop client built with **`eframe` / `egui`** — zero Electron, zero WebView2, single native executable.

## Prerequisites

- **Rust** (1.77+ recommended): install via [rustup.rs](https://rustup.rs/)
- **Windows 10/11** (uses native Direct3D 11 + Windows `MediaPlayer` for `.mp4`/`.webm` backgrounds and Segoe UI / Emoji fonts for full Unicode support)

## Getting Started

1. **Clone the repository:**
   ```bash
   git clone https://github.com/neenerweener/SkubChat.git
   cd SkubChat
   ```

2. **Run in development mode:**
   ```bash
   cargo run
   ```

3. **Build a release binary:**
   ```bash
   cargo build --release
   ```
   The compiled executable will be at `target/release/skub-chat-pure-rust.exe`.

## Data & Portable Mode

- **Default location (Windows):** `%APPDATA%\horizon-rust`
  - `accounts.json` — saved login accounts
  - `settings.json` — pinned channels/PMs, background URL, video volume, chat/bubble opacity, font size, hidden ads, chatlog history limit
  - `logs\<Character>\<Conversation>_YYYY-MM-DD.jsonl` — chat logs
- **Portable mode:** Create a `horizon-data` folder next to the executable (or in your working directory) and all settings, accounts, and logs will be stored there instead.
