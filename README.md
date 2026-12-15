# Prismine (Horizon, WASM)

Prismine is an assisted mining mod for Horizon featuring target detection, a lightweight visual outline, and mining modes. Break one block and the whole connected vein goes with it, or dig in shapes (Vein, 3x3, and 1x2) up to 64 blocks per break, with drops and experience gathered where you started.

## Build & Install

1. Build the WebAssembly mod package:
   ```sh
   cargo horizon-mod build --wasm
   ```
   Output: `target/horizon-mod/prismine.hmod`

2. Install: copy `prismine.hmod` into the game's `horizon-mods` folder (Mods screen > Open Mods Folder) and add `mod.prismine:true` to `horizon-mods.txt`.

## Controls

- **Prismine: Toggle** — toggle assisted mining on/off.
- **Prismine: Cycle Mode** — switch between Vein, 3x3, and 1x2 modes.
