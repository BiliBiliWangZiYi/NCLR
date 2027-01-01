# Rustematica

<img src="icon.png" alt="Rustematica icon" width="128" align="right">

**Version 1.0.4** · Native Rust mod for Horizon (Minecraft Java Edition 26.3)

**English** | **Русский**

Rustematica is a schematic viewer, verifier and building assistant for Horizon. It loads Litematica (`.litematic`) and Sponge (`.schem` v2/v3) schematics, renders detailed ghost block models with real textures, verifies the world, helps place blocks with Easy Place, and can save a selected world area back into a `.litematic` schematic.

### Where to put schematics

**Put `.litematic` / `.schem` files into `%APPDATA%\rustematica\schemas\`** — on Windows this is `C:\Users\<your name>\AppData\Roaming\rustematica\schemas\`. Rustematica automatically picks up new, changed and removed files from this folder about every 2 seconds (press **Reload** on the **Schemas** tab or run `/rustematica reload` for an immediate refresh). Open the **Schemas** tab in game (`O`), select the schematic and press **Add placement**. Schematics saved with `/rustematica save-schema <name>` are written to this same folder. On first launch, data from the previous `%APPDATA%\rustematic\` and older `%APPDATA%\horizon_schematic\` folders is copied into `%APPDATA%\rustematica\` automatically if the new folder does not exist yet.

## English

### Features

- **Minecraft Java Edition 1.20–26.3 schematics**: all releases are supported: 1.20, 1.20.1, 1.20.2, 1.20.3, 1.20.4, 1.20.5, 1.20.6, 1.21, 1.21.1, 1.21.2, 1.21.3, 1.21.4, 1.21.5, 1.21.6, 1.21.7, 1.21.8, 1.21.9, 1.21.10, 1.21.11, 26.1, 26.1.1, 26.1.2, 26.2, 26.3. Renamed blocks and changed block-state properties are normalized automatically on load.
- **Auto-refresh from the schemas folder**: new, changed and deleted `.litematic` / `.schem` files in `%APPDATA%\rustematica\schemas\` are detected automatically about every 2 seconds. New schematics appear in the list, changed files reload and update existing placements in place (their comparison cache resets), and deleted files unload their schematics and placements. Failed reloads keep the previous cached schema and show the error in the status bar.
- **Real block models with working transparency**: stairs, slabs, doors, fences, walls, glass, panes and other blocks are rendered from the player's own blockstate files, baked models and sprites at runtime. Placement opacity and status colour are applied to every face, including translucent blocks.
- **Stable translucent rendering**: the engine's terrain-model path depth-tests ghosts so they do not show through real blocks and sorts translucent copies far-to-near.
- **Automatic world verification** (runs even with `Compare: off`):
  - correctly installed blocks are highlighted in solid green (visible at night);
  - uninstalled blocks are translucent with a thin outline (natural textures with `Compare: off`, red/pink with `Compare: on`);
  - incorrectly installed blocks (wrong block or wrong state) are solid bright-red full cubes.
- **Placement control**: rotate, mirror, move, layers (`all`, `single`, `range`, `above`, `below`, `player`), opacity, render styles, comparison modes (`off`, `on`, `highlight`).
- **Schematic movement**: Free placement (move via menu or `Alt+arrows` / `Alt+PageUp/PageDown`) and Crosshair binding (schematic edge follows the block under the crosshair).
- **Easy Place**: right-click or hold right-click a face next to a missing block; Rustematica selects the right hotbar slot automatically, or swaps the item from the main inventory into the selected slot via a normal menu click. If the item is missing from the inventory it stays enabled, shows a hint and waits. Placement uses the normal player `key.use` action.
- **Schematic creation**: select two corners with `G`/`H` (or `/rustematica sel1 x y z`, `/rustematica sel2 x y z`) and run `/rustematica save-schema <name>`. Saves a `.litematic` with full block states (stairs facing/half/shape, slabs type/waterlogged, glass, panes, carpets, tripwire, etc.), atomic writes, overwrite confirmation and `.bak` backups. Unloaded chunks are refused unless `export_unloaded_mode=1`.
- **Materials list**: totals, found and missing counts for the current placement or selected schema.
- **Six-tab GUI** (Schemas, Places, Layers, Verify, Mats, Settings) with scrolling and persistent settings.
- **Rebindable hotkeys** under `Settings → Controls → Rustematica`.
- **Chat commands** `/rustematica ...` and alias `/rtm ...`.
- **Localization**: `en_us` and `ru_ru`.

### Installation

1. Install `rustematica.hmod` (in `dist/rustematica-1.0.4.hmod`) into the launcher's `horizon-native-mods` folder.
2. Build and trust the native code with Horizon Launcher 0.2.0:
   ```sh
   horizon-launcher native-build --trust-native-code --version nightly-2026-12-20-c666da0 <path-to-this-folder>
   ```
   (or run `horizon-launcher native-build --trust-native-code` for installed mods).
3. Launch Horizon (Minecraft 26.3, Horizon commit `c666da0`).
4. **Where to put schematics:** copy `.litematic` / `.schem` files into `%APPDATA%\rustematica\schemas\` (`C:\Users\<your name>\AppData\Roaming\rustematica\schemas\`); they are picked up automatically within about 2 seconds, or press **Reload** on the Schemas tab / run `/rustematica reload` for an immediate refresh. Data from the previous `%APPDATA%\rustematic\` and older `%APPDATA%\horizon_schematic\` folders is migrated automatically on first launch.

The mod performs no network requests and does not launch external programs. The `.hmod` package contains no Minecraft/Mojang game-data tables: block-state defaults, blockstate files, model geometry and textures are read from the player's running game and active resource packs.

### Building and testing

The mod compiles against the Horizon native SDK (`horizon-mod-api`). In the development workspace the pinned SDK lives at `.horizon/sdk`. Source builds and tests are handled by `cargo`:

```sh
cargo test
```

Release package (manual deterministic zip used in this repository):

```text
horizon-mod.toml, icon.png, Cargo.toml, Cargo.lock, LICENSE, README.md, assets/**, src/**
```

The built release artifact is `dist/rustematica-1.0.4.hmod`.

### Removal

1. Remove `rustematica.hmod` from `horizon-native-mods` (or disable it on the launcher's Mods page).
2. Remove `mod.rustematica:true` from `horizon-mods.txt` if present.
3. Run `horizon-launcher native-build --trust-native-code` again.
4. Optionally delete `%APPDATA%\rustematica\`.

### Hotkeys

All bindings can be changed in game: **Settings → Controls → Rustematica**.

| Default key | Action |
|-------------|--------|
| `O` | Open/close schematic screen |
| `N` | Next placement |
| `R` | Rotate placement (`Shift+R` — counter-clockwise) |
| `M` | Mirror placement |
| `]` / `[` | Layer up/down |
| `K` | Easy Place |
| `C` | World verification |
| `G` / `H` | Selection point 1/2 |
| `V` | Start/stop moving placement |
| `Alt+←/→`, `Alt+↑/↓`, `Alt+PageUp/PageDown` | Shift placement along X, Z, Y |

### Chat commands

Root `/rustematica`, short alias `/rtm`:

`help`, `status`, `list`, `schemas`, `reload`, `save`, `gui`, `select-schema`, `add`, `addat`, `select`, `next`, `remove`, `clear`, `pos`/`move`, `rotate`, `mirror`, `layer`, `opacity`, `style`, `compare`, `verify`, `mode`, `bind`, `shift`/`offset`, `visible`, `easyplace`, `settings`, `set`, `materials`, `sel1`, `sel2`, `clear-sel`, `save-schema`.

Examples:

```text
/rustematica sel1 100 64 -20
/rustematica sel2 116 80 -4
/rustematica set author Steve
/rustematica set description my house
/rustematica save-schema my_house
/rustematica save-schema my_house confirm
```

See [docs/user-guide.md](docs/user-guide.md) for the full guide.

### Project structure

```text
rustematica/
├── horizon-mod.toml          # mod manifest (id rustematica, version 1.0.4, Horizon pins)
├── Cargo.toml / Cargo.lock   # Rust package and pinned dependencies
├── icon.png                  # mod icon (512×512)
├── README.md                 # English + Russian documentation
├── LICENSE                   # MIT
├── CHANGELOG.md
├── COMPATIBILITY.md          # Horizon/Minecraft/schematic compatibility
├── assets/rustematica/       # localization files
├── src/                      # mod source (core, rendering, commands, GUI, capture, tests)
├── docs/                     # architecture, format, user guide, API gaps, test plan
├── dist/                     # release .hmod package
└── .github/workflows/        # GitHub release workflow
```

### Compatibility

See [COMPATIBILITY.md](COMPATIBILITY.md). Verified with Horizon Launcher 0.2.0, Minecraft 26.3, Horizon commit `c666da0ce8ba97d5542e9d321d40f9df10455e29`.

### License

MIT — see [LICENSE](LICENSE).

---

## Русский

**Rustematica** — нативный Rust-мод для Horizon (Minecraft Java Edition 26.3): просмотр схем, проверка постройки, помощник установки блоков и создание схем из выделенной области мира.

### Куда положить схемы

**Положите файлы `.litematic` / `.schem` в папку `%APPDATA%\rustematica\schemas\`** — на Windows это `C:\Users\<имя>\AppData\Roaming\rustematica\schemas\`. Rustematica автоматически подхватывает новые, изменённые и удалённые файлы из этой папки примерно каждые 2 секунды (кнопка **Reload** на вкладке **Schemas** или `/rustematica reload` по-прежнему запускает обновление сразу). Откройте в игре вкладку **Schemas** (`O`), выберите схему и нажмите **Add placement**. Схемы, сохранённые командой `/rustematica save-schema <name>`, записываются в эту же папку. При первом запуске данные из предыдущей папки `%APPDATA%\rustematic\` и старой `%APPDATA%\horizon_schematic\` автоматически копируются в `%APPDATA%\rustematica\`, если новой папки ещё нет.

### Возможности

- **Схемы Minecraft Java Edition 1.20–26.3**: поддерживаются все релизы: 1.20, 1.20.1, 1.20.2, 1.20.3, 1.20.4, 1.20.5, 1.20.6, 1.21, 1.21.1, 1.21.2, 1.21.3, 1.21.4, 1.21.5, 1.21.6, 1.21.7, 1.21.8, 1.21.9, 1.21.10, 1.21.11, 26.1, 26.1.1, 26.1.2, 26.2, 26.3. Переименованные блоки и изменившиеся свойства block state нормализуются автоматически при загрузке.
- **Авто-обновление схем из папки**: новые, изменённые и удалённые файлы `.litematic` / `.schem` в `%APPDATA%\rustematica\schemas\` обнаруживаются автоматически примерно раз в 2 секунды. Новые схемы появляются в списке, изменённые перечитываются и обновляют существующие размещения на месте (кэш сравнения сбрасывается), а удалённые выгружают свои схемы и размещения. При ошибке перечитывания сохраняется предыдущая схема из кэша, а ошибка показывается в статус-баре.
- **Настоящие модели блоков и рабочая прозрачность**: лестницы, плиты, двери, заборы, стены, стекло, панели и другие блоки рисуются из собственных blockstate-файлов, моделей и спрайтов игры во время работы. Прозрачность размещения и цвет статуса применяются ко всем граням, включая полупрозрачные блоки.
- **Стабильный полупрозрачный рендер**: движок проверяет глубину для призраков (они не просвечивают сквозь реальные блоки) и сортирует полупрозрачные копии от дальних к ближним.
- **Автоматическая проверка мира** (работает даже при `Compare: off`):
  - правильно установленные блоки — плотная зелёная подсветка (видно даже ночью);
  - неустановленные — полупрозрачные с тонкой окантовкой (натуральные текстуры при `Compare: off`, красно-розовые при `Compare: on`);
  - неправильно установленные блоки (другой блок или состояние) — плотный ярко-красный куб.
- **Управление размещением**: поворот, отражение, перемещение, слои (`all`, `single`, `range`, `above`, `below`, `player`), прозрачность, стили отображения, режимы сравнения (`off`, `on`, `highlight`).
- **Перемещение схемы**: Free placement (смещение из меню или `Alt+стрелки` / `Alt+PageUp/PageDown`) и Crosshair binding (край схемы следует за блоком под прицелом).
- **Easy Place**: нажмите или удерживайте ПКМ по грани рядом с отсутствующим блоком — мод сам выберет слот хотбара или перенесёт предмет из основного инвентаря в выбранный слот обычным menu-кликом `Swap`. Если предмета нет в инвентаре, Easy Place остаётся включённым и ждёт. Установка идёт штатным действием игрока `key.use`.
- **Создание схем**: выделите два угла клавишами `G`/`H` (или `/rustematica sel1 x y z`, `/rustematica sel2 x y z`) и выполните `/rustematica save-schema <name>`. Схема сохраняется в `.litematic` с полными состояниями блоков (ступеньки: facing/half/shape; плиты: type/waterlogged; стекло/панели, ковры, нити/tripwire и др.), атомарной записью, подтверждением перезаписи и `.bak`-копией. Незагруженные чанки отклоняются, если не включён `export_unloaded_mode=1`.
- **Список материалов**: всего/найдено/не хватает для текущего размещения или выбранной схемы.
- **GUI из 6 вкладок** (Schemas, Places, Layers, Verify, Mats, Settings) с прокруткой и сохранением настроек.
- **Переназначаемые горячие клавиши** в `Settings → Controls → Rustematica`.
- **Чат-команды** `/rustematica ...` и алиас `/rtm ...`.
- **Локализация**: `en_us` и `ru_ru`.

### Установка

1. Установите `rustematica.hmod` (в `dist/rustematica-1.0.4.hmod`) в папку `horizon-native-mods`.
2. Соберите и доверьте native-код через Horizon Launcher 0.2.0:
   ```sh
   horizon-launcher native-build --trust-native-code --version nightly-2026-12-20-c666da0 <путь-к-папке>
   ```
   (или `horizon-launcher native-build --trust-native-code` для установленных модов).
3. Запустите Horizon (Minecraft 26.3, коммит Horizon `c666da0`).
4. **Куда положить схемы:** скопируйте файлы `.litematic` / `.schem` в `%APPDATA%\rustematica\schemas\` (`C:\Users\<имя>\AppData\Roaming\rustematica\schemas\`); они подхватываются автоматически примерно через 2 секунды, либо нажмите **Reload** на вкладке Schemas / выполните `/rustematica reload` для немедленного обновления. Данные из предыдущей папки `%APPDATA%\rustematic\` и старой `%APPDATA%\horizon_schematic\` переносятся автоматически при первом запуске.

Мод не выполняет сетевых запросов и не запускает внешние программы. Пакет `.hmod` не содержит таблиц игровых данных Minecraft/Mojang: значения block state по умолчанию, blockstate-файлы, геометрия моделей и текстуры читаются из запущенной игры и активных наборов ресурсов игрока.

### Сборка и тесты

Мод собирается против native SDK Horizon (`horizon-mod-api`); в рабочем окружении SDK лежит в `.horizon/sdk`. Тесты:

```sh
cargo test
```

Релизный пакет `.hmod`: `dist/rustematica-1.0.4.hmod` (состав: `horizon-mod.toml`, `icon.png`, `Cargo.toml`, `Cargo.lock`, `LICENSE`, `README.md`, `assets/**`, `src/**`).

### Удаление

1. Удалите `rustematica.hmod` из `horizon-native-mods` (или отключите мод в лаунчере).
2. Уберите `mod.rustematica:true` из `horizon-mods.txt`.
3. Снова запустите `horizon-launcher native-build --trust-native-code`.
4. При желании удалите `%APPDATA%\rustematica\`.

### Горячие клавиши

Все привязки настраиваются в игре: **Settings → Controls → Rustematica**.

| Клавиша по умолчанию | Действие |
|---------|----------|
| `O` | Открыть/закрыть экран схем |
| `N` | Следующее размещение |
| `R` | Повернуть размещение (`Shift+R` — против часовой) |
| `M` | Отразить размещение |
| `]` / `[` | Слой вверх/вниз |
| `K` | Easy Place |
| `C` | Проверка мира |
| `G` / `H` | Точка выделения 1/2 |
| `V` | Начать/остановить перемещение схемы |
| `Alt+←/→`, `Alt+↑/↓`, `Alt+PageUp/PageDown` | Сдвиг схемы по X, Z, Y |

### Чат-команды

Корень `/rustematica`, короткий алиас `/rtm`: `help`, `status`, `list`, `schemas`, `reload`, `save`, `gui`, `select-schema`, `add`, `addat`, `select`, `next`, `remove`, `clear`, `pos`/`move`, `rotate`, `mirror`, `layer`, `opacity`, `style`, `compare`, `verify`, `mode`, `bind`, `shift`/`offset`, `visible`, `easyplace`, `settings`, `set`, `materials`, `sel1`, `sel2`, `clear-sel`, `save-schema`.

Подробнее — [docs/user-guide.md](docs/user-guide.md).

### Совместимость

См. [COMPATIBILITY.md](COMPATIBILITY.md). Проверено на Horizon Launcher 0.2.0, Minecraft 26.3, коммит Horizon `c666da0ce8ba97d5542e9d321d40f9df10455e29`.

### Лицензия

MIT — см. [LICENSE](LICENSE).
