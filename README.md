<div align="center">

# Scanner

**Fast native Windows disk space analyzer in Rust with a modern radial sunburst UI and NTFS MFT acceleration**

**English** · [Русский](README.ru.md)

[![Release](https://img.shields.io/github/v/release/Blari/disk-scanner?style=flat-square&color=4D7CFF)](https://github.com/Blari/disk-scanner/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/Blari/disk-scanner/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/Blari/disk-scanner/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/Rust-2024-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011-0078D6?style=flat-square&logo=windows)](https://github.com/Blari/disk-scanner/releases/latest)
[![Engine](https://img.shields.io/badge/Engine-NTFS%20MFT%20%2B%20Win32%20Parallel-2ED47A?style=flat-square)](#scanning-engines)
[![Binary](https://img.shields.io/badge/Portable%20EXE-~5%20MB%20(0%20DLLs)-5085FF?style=flat-square)](#download)
[![License](https://img.shields.io/badge/License-MIT-8B94A8?style=flat-square)](LICENSE)

<br/>

<img src="docs/screenshot-en.png" alt="Scanner — Dark Theme" width="900"/>

</div>

---

## Overview

**Scanner** is a modern Rust reimagining of Steffen Gerlach's classic Windows disk analyzer. It maps drives and folders onto an interactive multi-level radial sunburst chart so you can spot large folders in seconds, drill straight into them, and clean up space safely.

- **Single portable executable (~5 MB):** links only against standard Windows system DLLs — no installers, no runtime dependencies.
- **Dark & Light themes + EN / RU localization + Lucide Icons:** auto-detects Windows UI language with a one-click `EN`/`RU` header toggle, crisp native Segoe UI typography (`segoeui.ttf` / `segoeuib.ttf`), and embedded Lucide vector icons at any DPI.
- **Low-memory arena tree:** stores all nodes in a flat arena with a shared string slab and intrusive sibling lists for instant sorting, in-place folder rescans, and live deletions without rescanning the drive.

## Themes & Design Evolution

| Dark Theme | Light Theme |
| :---: | :---: |
| <img src="docs/screenshot-en.png" alt="Scanner Dark Theme" width="430"/> | <img src="docs/screenshot-light-en.png" alt="Scanner Light Theme" width="430"/> |

<details>
<summary>Original UI concept mockup vs. native Rust build</summary>

| Concept Mockup | Live Rust Application |
| :---: | :---: |
| <img src="docs/mockup.jpg" alt="UI Concept Mockup" width="430"/> | <img src="docs/screenshot-en.png" alt="Live Rust App" width="430"/> |

</details>

## Scanning Engines

Scanner automatically chooses the fastest available method for the selected target:

| Mode | When used | How it works |
| :--- | :--- | :--- |
| **NTFS MFT** | NTFS drive root + Administrator | Reads raw `$MFT` extents directly via `\\.\X:` and `FSCTL_GET_NTFS_VOLUME_DATA`, parses fragmented `$ATTRIBUTE_LIST` runs and applies NTFS USA fixup in RAM. Click **`MFT · Admin`** in the header to relaunch elevated in one click. |
| **Multi-threaded Win32** | Standard user, non-NTFS volumes, or custom folders | Parallel `rayon` walk over `FindFirstFileExW` (`FindExInfoBasic` + `FIND_FIRST_EX_LARGE_FETCH`) with reparse-point/junction loop protection. |

### Measured Performance

Tested on real NTFS drives on Windows 11 (non-elevated multi-threaded Win32 mode; elevated NTFS MFT mode reads `$MFT` sequentially without per-directory syscalls):

| Target | Files | Data Size | Mode | Time |
| :--- | ---: | ---: | :--- | ---: |
| `D:\Work\PC` | 201,212 | 8.3 GB | Multi-threaded Win32 | **0.12 s** |
| Full `D:\` drive (warm cache) | 1,744,768 | 307 GB | Multi-threaded Win32 | **3.20 s** |
| Full `D:\` drive (cold cache) | 1,744,569 | 307 GB | Multi-threaded Win32 | **12.3 s** |

## Features & Controls

- **Drive cards & Combined view (`All Drives`):** live disk usage bars for every local drive plus a merged sunburst across all fixed drives.
- **Custom folders:** pick any folder via **`Folder...`**, pass a path as a CLI argument, or drag-and-drop a folder straight onto the window.
- **Interactive sunburst:** hover any slice to inspect path, size, file count, and share `%`; toggle proportional **Free Space** vs **360°** fill; adjust ring depth (`2–12`).
- **Context menu (Right-click on any slice):** open in Explorer, open terminal (Windows Terminal / PowerShell), copy full path, rescan a single subfolder, or safely move to the Recycle Bin (`SHFileOperationW` + `FOF_ALLOWUNDO`) with confirmation and instant chart update.

| Action | Shortcut / Gesture |
| :--- | :--- |
| Drill into folder | Left-click wedge |
| Go up one level | Click center hub or `Alt + ↑` |
| Back in history | `Backspace` or `Alt + ←` |
| Context menu (Explorer / Terminal / Delete) | Right-click any wedge |
| Rescan current view | `F5` |
| Adjust ring depth (`2–12`) | `+` / `-` |
| Scan custom folder | Drag & drop folder or **`Folder...`** |
| Close menu / modal | `Esc` |

## Architecture

```text
src/
├── main.rs            # Entry point, CLI args (--light/--dark, --lang), fonts, app icon
├── i18n.rs            # EN / RU localization and Windows UI language auto-detection
├── tree.rs            # Compact arena tree, string slab, deletion, subtree replace, combined merge
├── win_api.rs         # Win32 drives, elevation/runas, Explorer, Terminal, Recycle Bin
├── scanner/
│   ├── mod.rs         # Async scan controller, progress atomics, auto MFT/Walk selection
│   ├── mft.rs         # Direct NTFS $MFT reader (runlists, $ATTRIBUTE_LIST, USA fixup)
│   └── walk.rs        # Parallel FindFirstFileExW + rayon directory walker
└── ui/
    ├── mod.rs         # Custom frameless window, header breadcrumbs, sidebar, dock, modals
    ├── sunburst.rs    # Tessellated annular sector mesh renderer & polar hit-testing
    ├── icons.rs       # Lucide Icons font renderer + procedural sunburst app logo
    └── theme.rs       # Dark & Light palettes + 6-family sunburst color ramp
```

## Download

Grab the standalone portable `scanner.exe` (built cleanly from source via GitHub Actions, with SHA-256 checksum) from the [Releases](https://github.com/Blari/disk-scanner/releases/latest) page — no installation required.

## Build & Run

Requires the Rust toolchain on Windows (`x86_64-pc-windows-msvc` or `x86_64-pc-windows-gnu` with MinGW-w64):

```powershell
# Run unit & filesystem tests
cargo test

# Build optimized standalone executable
cargo build --release
```

The portable binary is built at `target\release\scanner.exe`. Optional CLI arguments:

```powershell
.\target\release\scanner.exe "D:\Work"
.\target\release\scanner.exe --light --lang en "D:\"
```

## License

[MIT](LICENSE)
