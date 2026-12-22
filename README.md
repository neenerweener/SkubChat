# Skub-Chat (Pure Rust)

A lightweight, native **F-Chat** desktop client written in **pure Rust** using **`eframe` / `egui`** — zero Electron, zero WebView2, single native executable.

## Features

- **F-Chat Protocol & API**: Full F-List ticket authentication, character selection (2-column grid, click/double-click), WebSocket chat, channels, and private messages.
- **Sidebar**:
  - **PMs** above **Channels**, with character avatars, unread counters, **`🟢` / `🔴`** pin toggles (persisted across restarts), and **`✖`** close/leave buttons.
  - Clickable own character status (**Online**, **Looking**, **Away**, **Busy**, **DND** + custom status message).
- **Members & Friends Panel**:
  - Tabbed **Members** and **Friends** (friends + bookmarks) lists.
  - Sorted by **Channel Moderators (`🛡`) → Friends (`♥`, per-character) → Bookmarks (`★`) → Others**, preserving F-List gender colors and status dots.
- **Right-Click User Context Menu**:
  - **View Conversation**, **Open Conversation**, **Profile** (opens in browser), **View Memo** (F-List memo editor), **Bookmark / Unbookmark**, **Hide Ads / Unhide Ads**, **Ignore / Unignore**, and **Report user** (uploads logs & submits `SFC` alert).
- **Profile Viewer**:
  - **Overview**, **Info**, and **Images** tabs (capped at 75% window width).
  - Base info panel on the left; full BBCode description with **inline images (`[img=...]`)** and **nested `[collapse]` boxes** on the right.
  - **Images** tab with `◀` / `▶` & Left/Right arrow navigation, sequential image preloading, and a **Save Image** button (downloads to your Downloads folder).
- **Bottom BBCode Composer**:
  - Always pinned to the bottom of the chat window.
  - Formatting toolbar (`B`, `I`, `U`, `S`, Color, `x²` `[sup]`, `x₂` `[sub]`, URL, User, Icon, Eicon, Spoiler, Noparse, Help, Live Preview), character counter (`0 / 4096` or `0 / 50000` for Ads), and **Chat / Ads** mode toggle.
  - Highlighting text and clicking a BBCode button wraps the selection; pasting an `http://` or `https://` link auto-wraps it as `[url=LINK][/url]`.
- **Custom Backgrounds & Visuals**:
  - Supports images, animated `.gif`/`.webp`, and hardware-accelerated looping **`.mp4` / `.webm`** videos via native Windows `MediaPlayer` + Direct3D 11 (with an automatic **Video Volume** slider when the video has audio).
  - Adjustable **Chat Opacity**, **Bubble Opacity**, **Font Size**, and **Chatlog History** limit in Settings.
  - Full Windows Unicode, symbol, emoji, and true bold font support.

## Prerequisites

- **Rust** (1.77+ recommended): install via [rustup.rs](https://rustup.rs/)
- **Windows 10/11** (uses native Direct3D 11 + Windows `MediaPlayer` for `.mp4`/`.webm` backgrounds and Segoe UI / Symbol / Emoji fonts)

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

3. **Run unit tests:**
   ```bash
   cargo test
   ```

4. **Build a release binary:**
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
