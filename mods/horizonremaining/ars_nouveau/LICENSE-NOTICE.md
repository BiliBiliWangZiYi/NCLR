# Licence notice — Ars Nouveau: LGPL-3.0 code, regenerated assets (assets-ARR split)

> **Superseding ruling (2026-12-13, migration slice).** The historical text below
> recorded slice 1 under the old rank-4 wording ("local-only forever", carried
> ARR assets). The campaign's 2026-11-21 assets-ARR split supersedes it:
> `python3 var/autopilot/dispatch-gate.py ars_nouveau` exits 0 —
> *"licence -> assets-ARR only, code=LGPL-3.0-only: port mechanics, regenerate
> every asset (0 bytes from the jar)"*. This migration therefore ships **no**
> jar assets: `tools/gen_assets.py` regenerates every texture, model, lang file
> and data declaration (jar-derived asset bytes measured **0** in `notes.md`),
> so the package is publishable under LGPL-3.0 with its source. First
> publication is the orchestrator/publisher's step, not this slice's.
> The historical record follows unchanged.


## What the jar actually says (the artefact, not the catalogue)

Read from the pack's own file, kept at
`ports/_shared/licence-cache/ars_nouveau-1.21.1-5.13.4.jar`
(SHA-1 `50d712209c921e5af2d2983f424178c94277db0a`,
SHA-256 `6bd42eae022c6b78fb907e24bede2601af32861e238dcce2573ede23c9aec86c`):

- `META-INF/neoforge.mods.toml`: `license="GNU GENERAL PUBLIC LICENSE"`
  (both the jar-level and the `[[mods]]` entry). This is what
  `python3 ports/tools/precheck-mod.py ars_nouveau` reads, and it reports
  **GPL, rank 1 (copyleft)**.
- **Correction (2026-11-10, orchestrator):** the ARR sentence is **not** inside
  the shipped jar. This jar's `META-INF/LICENSE.txt` (26,085 B) is an aggregated
  Apache-2.0 + MIT + BSD + LGPL file with no asset clause. The text below is the
  **upstream project's `license.txt`** (fetched from
  `raw.githubusercontent.com/baileyholl/Ars-Nouveau/main/license.txt`, verified
  2026-11-10), which is the licence the project states for its work. The ruling is
  unchanged — a content carry is the assets and they are ARR — but the source of
  the clause is the project's licence file, not the jar's aggregate.
- Upstream `license.txt`, first line, verbatim:

  > All assets including textures and models are All Rights Reserved unless
  > otherwise stated or explicit permission is granted. You may not
  > redistribute or modify any of the assets without explicit permission from
  > the author.

  The rest of that file is the GNU **Lesser** General Public License, version 3,
  with a trailing note that LambDynamicLights-related work is MIT.

**So the code is LGPL-3.0 and the assets are All Rights Reserved.** AGENTS.md §8
and ARCHITECTURE.md §8 state the rule this triggers: *a mod whose code is libre
but whose assets are ARR is rank 4 for porting purposes, because the assets are
what a content port carries.* The `precheck-mod.py` verdict reads the manifest
alone, so its rank-1 "copyleft, publishable" reading is **wrong for this mod** —
the bundled `LICENSE.txt` wins, exactly as "the jar wins over every catalogue"
says.

## What that means here

| | |
|---|---|
| Code | LGPL-3.0 (`LICENSE`, plus `LICENSE-GPL-3.0.txt` for the GPL-3 text LGPL-3 incorporates) |
| Assets (blockstates, models, textures) | **All Rights Reserved** |
| Campaign licence rank | **4 — local-only forever** |
| Published? | **No, never**, and no PR to `horizon-rust/horizon-mods` |

The maintainer's 2026-11-09 publishing approval covers permissive **and**
copyleft ports; it explicitly does **not** extend to ARR/NC/ND, unknown or
custom-term mods. Because the assets are ARR, this port inherits nothing from
that approval: it cannot be published, and its `.hmod` carries upstream textures
that may not be redistributed.

The brief that dispatched this slice described the mod as "GPL-3.0-only
(copyleft — complete source in the repo, PR carries the reviewer note)". That is
the manifest's reading only; it conflicts with the jar's own `LICENSE.txt`, so
the brief's publishing plan does not apply. The port was built anyway because
the ORCHESTRATOR dispatched it explicitly (the ARR rule's exception (c): *the
user explicitly asks*), and its evidence has value — it is recorded **local-only**
with this notice.

## Why it was built rather than refused outright

- The behaviour (source production, storage and a paid spell cast across block
  entities) is engine work that a rank-0 mod will need again; the slice proves
  `native_with_mod_block_entity`, a sampled field and a mob-targeted cast on the
  pin.
- Everything is local: no registry entry, no release, no PR.
- The assets are carried **only** inside this working tree (as
  `mob_grinding_utils` does for its own ARR content), never uploaded anywhere.

## If this port is ever wanted upstream

It cannot go as-is. The lawful paths are (a) the author grants permission to
redistribute the assets, or (b) the content is rebuilt from assets authored
here (models and textures), at which point the *code* half is LGPL-3.0 and the
*new* assets are ours to license. Neither has been done: this slice carries
upstream's textures so the blocks look like Ars Nouveau's in game.

## Provenance

| Field | Value |
|---|---|
| Source mod | Ars Nouveau 1.21.1-5.13.4 (`ars_nouveau`) |
| Jar | `ars_nouveau-1.21.1-5.13.4.jar`, 19,872,506 B, SHA-1 `50d712209c921e5af2d2983f424178c94277db0a` |
| Upstream repo | <https://github.com/baileyholl/Ars-Nouveau>, commit `d2d1401cff26fbe7c9a40b063a21aafbdb911496` (branch `main`, `gradle.properties` `mod_version=5.13.5`; the pack's jar is 5.13.4 — one patch behind, same code areas) |
| Authorship | Bailey Hollingsworth, with credits to Vazkii, Azanor, Elucent, Gigahertz |
| Carried assets | `assets/ars_nouveau/{blockstates,models,textures}` for the three blocks — upstream's, All Rights Reserved |
| Written here | `mixins/ars_nouveau/*.rs`, `mixins/ars_nouveau/horizon-mixin.toml`, `content/` manifests, block declarations, item definitions and models, loot tables (26.3 shape), recipes (vanilla ingredients), lang, `tools/*` |
