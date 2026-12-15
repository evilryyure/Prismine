<img src=".github/assets/icon.png" width="120" align="right" alt="Prismine icon">

# Prismine

![Version](https://img.shields.io/badge/Version-v0.2.7-blue?style=flat-square)
![Platform](https://img.shields.io/badge/Platform-Horizon%20WASM-6f42c1?style=flat-square)
![Language](https://img.shields.io/badge/Language-Rust-orange?style=flat-square)
![License](https://img.shields.io/badge/License-MIT-green?style=flat-square)

### 📥 Download & Quick Install

**Download the latest `.hmod` binary directly from GitHub Releases:**

**[👉 Download Prismine v0.2.7 (`prismine.hmod`)](https://github.com/evilryyure/Prismine/releases/download/v0.2.7/prismine.hmod)**

1. Copy `prismine.hmod` into your game's `horizon-mods/` folder.
2. Add `mod.prismine:true` to `horizon-mods.txt`.

Prismine is an assisted mining mod for Horizon with real-time target detection, a subtle silver-blue geometric outline, and selectable excavation modes. Mine up to 64 blocks per use, with drops and XP gathered at the break origin.

## Mining Modes

| Mode | Description |
| --- | --- |
| **Vein** | Breaks connected blocks of the same type, up to 64 blocks. |
| **3x3** | Carves a 3x3 tunnel aligned with the targeted block face. |
| **1x2** | Mines a clean 1x2 passage forward. |

## Controls

- **Prismine: Toggle** — enable or disable assisted mining.
- **Prismine: Cycle Mode** — switch between Vein, 3x3, and 1x2.

## Preview

### Diamond vein outline

![Prismine outlining a diamond ore vein](.github/assets/diamond-vein-outline.jpg)

### Deepslate pillar excavation

| Before | After |
| --- | --- |
| ![Deepslate pillar before excavation](.github/assets/deepslate-before.jpg) | ![Deepslate pillar after excavation](.github/assets/deepslate-after.jpg) |

### Birch tree vein-felling

| Before | After |
| --- | --- |
| ![Birch tree before vein-felling](.github/assets/tree-before.jpg) | ![Birch tree after vein-felling](.github/assets/tree-after.jpg) |

### Cave excavation

![Large cave after excavation with Prismine](.github/assets/cave-excavation.jpg)

## Building from Source

### Requirements

- Rust
- Horizon SDK

Build the WebAssembly mod package with:

```sh
cargo horizon-mod build --wasm
```

The package is written to `target/horizon-mod/prismine.hmod`.

## Credits

Inspired by **Liteminer** by **iamkaf**; architecture, structure, and refinements by **ryyure**.
