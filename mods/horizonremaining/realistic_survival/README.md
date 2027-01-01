<p align="center"><img src="docs/presentation/logo.png" alt="Realistic Survival" width="420"></p>

<p align="center"><b>A more demanding survival game, where staying alive is truly rewarding.</b><br>
A native Rust mod for <a href="https://playhorizon.dev">Horizon</a> (Minecraft 26.3).</p>

<p align="center"><img src="docs/presentation/titre-boucle.gif" alt="Title screen" width="640"></p>

[Version française plus bas](#version-française)

## What it does

Realistic Survival makes Minecraft harder on purpose. The climate, the seasons, thirst and food all push back, so
every winter you get through, every herd you keep alive and every full cellar feels earned. Where you build, what you
wear and what you store start to matter.

- **Body temperature.** Biome, altitude, time of day, weather and wind set the air temperature. Clothes, wetness and
  shelter decide how you feel it. You acclimatize over time.
- **Clothing.** Linen, straw and fur, each with its own warmth and its own breathability. Sew a wool or fur
  lining into any piece, coat it against rain.
- **Seasons.** Seasons last 28 days. Day length, the sun's path, light and foliage colors change smoothly through the
  year. Snow falls and stays in winter.
- **Wind.** From 90 km/h, windstorms push you out in the open, warned beforehand by ground-tinted dust. Storms make cold bite harder, and desert winds carry burning heat.
- **Thirst.** Drink from rivers, rain or a flask. Raw water can make you sick: boil it or filter it.
- **Farming.** Each crop has its own temperature range and season. Frost kills, heat scorches; mulch, fleece and shade
  cloth protect.
- **Husbandry.** Each animal has its own comfort range. Stressed animals stop breeding, give less milk, eggs and wool,
  then lose health; they do not spawn where the climate would kill them.
- **Shelter and heat.** Heat spreads block by block. A fireplace or a stove warms a room; air goes bad deep underground.
- **Food storage.** Food spoils. Salt it, dry it, smoke it or put it in jars; keep it cool in a cellar or a blue ice fridge, where food freezes below 0 °C.

Every value can be read: the HUD and the `/survie` command tell you why you are cold, thirsty or sick.

## Texture pack and music

The project comes with its own **128 px texture pack** (PBR: relief and reflections; 64 and 32 px versions too),
released separately, and with **new music**: a title theme and 26 situational ambient tracks included in the mod.

## Screenshots

![128 px texture pack sample](docs/presentation/echantillon-blocs-128.jpg)

![The seasons in a forest, same place: spring, summer, early, mid and late autumn, winter](docs/presentation/saisons-128.jpg)

| | |
|---|---|
| ![Winter snow](docs/presentation/hiver-neige.jpg) | ![Sunset](docs/presentation/coucher-de-soleil.jpg) |
| ![Water](docs/presentation/gros-plan-eau.jpg) | ![Soil, grass and water](docs/presentation/gros-plan-terre-herbe-eau.jpg) |
| ![Stone and wood](docs/presentation/gros-plan-pierre-bois.jpg) | ![The mod's HUD](docs/presentation/hud-du-mod.jpg) |

Shown with the author's 128 px texture pack (released separately, not yet published) and the *Galaxie* shader
pack by Hipped. The mod works with any texture pack. The title screen above is drawn by the mod.

## Compatibility

| | |
|---|---|
| Game | Horizon for Minecraft 26.3, **Nightly 2026-12-13 · 7ec3f5b** only (pick it in the launcher; the Dec 6 build and older are not supported) |
| Type | native mod (compiled on your machine by the Horizon launcher) |
| Side | client and server; on a server, every player needs the mod |
| Languages | English and French (items, blocks, title screen, HUD, notebook, tooltips, messages and `/survie` command) |
| Version | 0.1.0-alpha.1 |

## Install

Available in alpha from the GitHub pre-release: in the Horizon launcher, use *Install from GitHub* on a **Nightly 2026-12-13 · 7ec3f5b** instance. The Horizon mod registry (*Mods* tab) will follow later.

## License

Code under [GPL-3.0](LICENSE), textures and sounds under [CC BY-SA 4.0](LICENSE-ASSETS): see
[LICENCES.md](LICENCES.md). The mod contains no Minecraft, Mojang or Microsoft files.

By **Kolann**.

---

## Version française

**Un jeu de survie plus exigeant, où tenir en vie apporte une vraie satisfaction.** Mod natif en Rust pour Horizon
(Minecraft 26.3). Le climat, les saisons, la soif et les vivres résistent : chaque hiver passé, chaque troupeau
gardé en vie, chaque cave pleine se mérite.

- **Température du corps** : le biome, l'altitude, l'heure, la météo et le vent font la température de l'air ; les
  vêtements, la mouillure et l'abri décident de ce que l'on ressent. Le corps s'acclimate.
- **Vêtements** : lin, paille et fourrure ; une doublure de laine ou de fourrure se coud dans n'importe quelle pièce,
  un enduit la protège de la pluie.
- **Saisons** de 28 jours : la durée du jour, la course du soleil, la lumière et la couleur des feuilles changent tout
  au long de l'année. La neige tombe et tient l'hiver.
- **Vent** : à partir de 90 km/h, les tempêtes poussent à découvert, annoncées par une poussière teintée du sol. Elles durcissent le froid et deviennent brûlantes dans le désert.
- **Soif** : rivières, pluie, gourde. L'eau crue peut rendre malade : on la fait bouillir ou on la filtre.
- **Cultures** : chaque plante a sa plage de température et sa saison ; le gel tue, la chaleur brûle ; paillage,
  voile et ombrière protègent.
- **Élevage** : chaque animal a sa plage de confort ; stressé, il ne se reproduit plus, donne moins, puis perd de la vie ; il
  n'apparaît pas là où le climat le tuerait.
- **Abri et chaleur** : la chaleur passe de bloc en bloc ; cheminée et poêle chauffent une pièce ; l'air se vicie dans
  les profondeurs.
- **Réserves** : les vivres se gâtent ; on les sale, les sèche, les fume ou les met en bocal, et on les garde au frais en cave ou dans un frigo à glace bleue, qui congèle sous 0 °C.

Tout se lit : le HUD et la commande `/survie` disent pourquoi on a froid, soif ou mal.

Le projet apporte aussi son **pack de textures 128 px** (PBR : relief et reflets ; versions 64 et 32 px), diffusé à
part, et de **nouvelles musiques** : un thème d'écran titre et 26 musiques d'ambiance par situation dans le mod.

Les captures montrent le pack de textures 128 px de l'auteur (diffusé à part, pas encore publié) et le pack de
shaders *Galaxie* de Hipped ; le mod marche avec n'importe quel pack de textures.

Compatibilité : Horizon pour Minecraft 26.3, **Nightly 2026-12-13 · 7ec3f5b** seulement (les builds plus anciennes ne sont pas prises en charge) ; client et serveur, sur un serveur chaque joueur a besoin du mod ; français et anglais (objets, blocs, écran titre, HUD, carnet, infobulles, messages et commande `/survie`).

Version `0.1.0-alpha.1` installable depuis la pré-release GitHub (lanceur Horizon, *Install from GitHub*, sur **Nightly 2026-12-13 · 7ec3f5b**) ; le registre des mods d'Horizon suivra ensuite. Code sous GPL-3.0, images et sons sous CC BY-SA 4.0. Par **Kolann**.
