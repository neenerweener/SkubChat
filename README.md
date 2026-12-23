# [Download Portable EXE here.](https://github.com/neenerweener/SkubChat/releases/download/v1.0/SkubChat-v1.0-windows-x64.zip)
If you wish to compile the chat yourself follow the steps below

A fast, lightweight F-Chat desktop client built in Rust.

Key Features

• Core Chat: Full F-List login, character selection, channels, and private messages (PMs).
• Organized Sidebar: Keeps PMs above channels with unread counts, pin toggles (🟢 / 🔴), close buttons, and quick status updates (Online, Looking, Away, Busy, DND).
• Sorted User Lists: Separates channel members from friends and bookmarks, sorting them by Moderators → Friends → Bookmarks → Everyone else.
• User Actions: Right-click any user to message them, view their profile or memo, bookmark, hide ads, ignore, or report them.
• Built-in Profile Viewer: View character details, BBCode descriptions, and image galleries (with keyboard navigation and a save-to-Downloads button).
• BBCode Composer: Pinned message bar with formatting buttons, live preview, character counters, and separate Chat and Ads modes.
• Custom Backgrounds & Themes: Supports static images, GIFs, and looping .mp4/.webm video backgrounds (with volume control), plus adjustable font sizes and transparency.

Requirements

• Windows 10 or 11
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
