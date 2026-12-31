# Seed Heart (`seedheart`)

An upgradeable crop growth accelerator block for **Horizon** (Minecraft 26.4.1 in Rust).  
Pure trait-based native mod (`api = "0.2"`, **0 mixins** — easy to port across Horizon updates).

![Seed Heart Levels](docs/preview_levels.png)

## Features
- **5 upgrade levels (`0 → 5`)** with changing 3D sprout models inside the glass dome (`seed_heart_0..5`).
- **Feed seeds** (wheat, beetroot, melon, pumpkin, torchflower) directly or via **hoppers**. Consumes 1 seed every 4 ticks; stops at level 5 and leaves excess seeds untouched.
- **Balanced crop acceleration:** every 40 ticks (2 s), crops on farmland in range receive an extra growth step. Overlapping hearts **never stack** (highest level wins, with deterministic tie-breaking for equal levels).
- **Custom copper/parchment GUI (`176×166`)** with sprout preview, progress bar, 5 level lights, hover tooltips, and a zone highlight button (`Shift + Right-Click` with empty hand also highlights the zone for 3 s).
- **Minimal performance impact:** zero custom shaders; server tick checks are bounded and event-driven.
- **Localized in 8 languages:** English, Russian, Simplified Chinese, Japanese, Spanish, German, French, Ukrainian.

![Seed Heart GUI](docs/preview_gui.png)

## Levels & Balance
| Level | Seeds to reach | Zone (`y -1..+1`) | Extra tick chance / 2 s | Approx. speedup |
| :---: | :---: | :---: | :---: | :---: |
| **1** | 16 | `5×5` | 3% | ×2 |
| **2** | 32 | `9×9` | 6% | ×3 |
| **3** | 64 | `13×13` | 9% | ×4 |
| **4** | 128 | `17×17` | 12% | ×5 |
| **5 (MAX)** | 256 | `21×21` | 32% | ×12 |

## Crafting Recipe
| | | |
| :---: | :---: | :---: |
| Glass | Glass | Glass |
| Copper Ingot | Dirt | Copper Ingot |
| Spruce Planks | Spruce Planks | Spruce Planks |

## Installation
1. Download `seedheart-0.1.0.hmod` from the [Releases](https://github.com/glitchsnake/seedheart/releases) page.
2. Put it in your Horizon instance's `horizon-native-mods/` folder and enable `seedheart`.
3. Rebuild native mods in Horizon Launcher (accepting the native-code prompt).

## License
MIT License — see [LICENSE](LICENSE).
