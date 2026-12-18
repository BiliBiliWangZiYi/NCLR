// Generate the pre-configuration client-side tables. No network or JAR input.
// NODE_PATH=/path/to/node_modules node tools/multiversion/generate.cjs [--check]
'use strict'
const fs = require('node:fs')
const path = require('node:path')
const assert = require('node:assert/strict')
const data = require('minecraft-data')
const versions = require('./versions.json')
const pkg = require('minecraft-data/package.json')
const legacy = require('minecraft-data/minecraft-data/data/pc/common/legacy.json')
const output = path.resolve(__dirname, '../../port/hzr-legacy/protocol')
assert.equal(pkg.version, '3.120.0')
const base = data(764)
const soundDeltas = require('./sound-deltas.json')
const reportsIndex = process.argv.indexOf('--reports')
const reports = reportsIndex === -1 ? null : path.resolve(process.argv[reportsIndex + 1])
const aliases = {
  flowing_water: 'water', flowing_lava: 'lava', grass_path: 'dirt_path',
  grass: 'grass', sign: 'oak_sign', wall_sign: 'oak_wall_sign', rose_red: 'red_dye',
  dandelion_yellow: 'yellow_dye', cactus_green: 'green_dye', silver_glazed_terracotta: 'light_gray_glazed_terracotta',
  silver_shulker_box: 'light_gray_shulker_box', stone_slab: 'stone_slab',
  zombie_pigman_spawn_egg: 'zombified_piglin_spawn_egg', scute: 'scute',
  pig_zombie: 'zombified_piglin', zombie_pigman: 'zombified_piglin',
  lava_slime: 'magma_cube', wither_boss: 'wither', snow_man: 'snow_golem',
  snowman: 'snow_golem', villager_golem: 'iron_golem', entity_horse: 'horse',
  ozelot: 'ocelot', mushroom_cow: 'mooshroom', ender_crystal: 'end_crystal',
  evocation_fangs: 'evoker_fangs', evocation_illager: 'evoker',
  vindication_illager: 'vindicator', illusion_illager: 'illusioner',
  eye_of_ender_signal: 'eye_of_ender', xp_bottle: 'experience_bottle', xp_orb: 'experience_orb',
  fireworks_rocket: 'firework_rocket', commandblock_minecart: 'command_block_minecart',
  'iron_golem}': 'iron_golem', hell: 'nether_wastes', sky: 'the_end',
  nether: 'nether_wastes', extreme_hills: 'windswept_hills', mountains: 'windswept_hills',
  swampland: 'swamp', mesa: 'badlands', ice_flats: 'snowy_plains', snowy_tundra: 'snowy_plains',
  wooden_button: 'oak_button', wooden_pressure_plate: 'oak_pressure_plate'
}
const key = name => aliases[name] ?? name
function states (property) {
  if (property.type === 'bool') return ['true', 'false']
  if (property.values) return property.values.map(String)
  return Array.from({ length: property.num_values }, (_, i) => String(i))
}
function unpack (b, id) {
  let n = id - b.minStateId
  const attrs = {}
  for (const f of b.states.slice().reverse()) {
    attrs[f.name] = states(f)[n % f.num_values]
    n = Math.floor(n / f.num_values)
  }
  return attrs
}
function pack (b, attrs) {
  const def = unpack(b, b.defaultState)
  let n = 0
  for (const f of b.states) {
    const values = states(f)
    let i = values.indexOf(attrs[f.name])
    if (i < 0 && f.values && f.values.includes('low') && attrs[f.name] === 'true') i = values.indexOf('low')
    if (i < 0) i = values.indexOf(def[f.name])
    n = n * f.num_values + i
  }
  assert(n >= 0 && n + b.minStateId <= b.maxStateId)
  return n + b.minStateId
}
const legacyName = name => key(name.replace(/^minecraft:/, '').split('[')[0])
function earlyStates () {
  const result = []
  for (const [pair, name] of Object.entries(legacy.blocks)) {
    const [id, meta] = pair.split(':').map(Number)
    const b = base.blocksByName[legacyName(name)]
    if (!b) continue
    const attrs = Object.fromEntries((name.match(/\[(.+)\]/)?.[1] || '').split(',').filter(Boolean).map(a => a.split('=')))
    result[id * 16 + meta] = pack(b, attrs)
  }
  // Directional blocks (chests, furnaces, ladders, portals) have no meta
  // zero state. Block events carry only a block id, so choose a valid
  // representative even when no such combination exists in the table.
  for (let start = 0; start < 4096; start += 16) {
    const fallback = [50, 75, 76].includes(start / 16)
      ? result[start + 5] : result.slice(start, start + 16).find(x => x != null)
    for (let i = start; i < start + 16; i++) result[i] ??= fallback ?? 0
  }
  return result
}
const early = earlyStates()
function blockStates (d) {
  const result = []
  for (const b of d.blocksArray) {
    const target = base.blocksByName[key(b.name)]
    if (!target) throw new Error('missing block ' + b.name)
    for (let id = b.minStateId; id <= b.maxStateId; id++) result[id] = pack(target, unpack(b, id))
  }
  return result
}
function items (d, numeric) {
  const ids = []
  if (numeric) {
    // Within a legacy id, keep all sixteen metadata values distinct. Tool
    // wear is carried in the stack's Damage tag, not the table index.
    for (const [pair, name] of Object.entries(legacy.items)) {
      const [id, meta] = pair.split(':').map(Number)
      if (meta < 16 && id < 4096) ids[id * 16 + meta] = base.itemsByName[legacyName(name)]?.id
    }
    ids[31 * 16] = base.itemsByName.dead_bush.id
    ids[44 * 16 + 2] = base.itemsByName.petrified_oak_slab.id
  }
  for (const item of d.itemsArray) {
    const index = item.id * (numeric ? 16 : 1)
    ids[index] ??= base.itemsByName[key(item.name)]?.id
  }
  return ids
}
// Before the unified spawn packet, object type ids were independent from
// mob ids. Some releases use the object data word to specialize minecarts.
const objects = {
  1: 'boat', 2: 'item', 3: 'area_effect_cloud', 10: 'minecart',
  11: 'chest_minecart', 12: 'furnace_minecart', 50: 'tnt', 51: 'end_crystal',
  60: 'arrow', 61: 'snowball', 62: 'egg', 63: 'fireball', 64: 'small_fireball',
  65: 'ender_pearl', 66: 'wither_skull', 67: 'shulker_bullet', 68: 'llama_spit',
  70: 'falling_block', 71: 'item_frame', 72: 'eye_of_ender', 73: 'potion',
  74: 'falling_block', 75: 'experience_bottle', 76: 'firework_rocket', 77: 'leash_knot', 78: 'armor_stand',
  79: 'evoker_fangs', 90: 'fishing_bobber', 91: 'spectral_arrow', 92: 'arrow', 93: 'dragon_fireball', 94: 'trident'
}
function remap (rows, target, transform = key) {
  const result = []
  const names = new Map(target.map(e => [e.name, e.id]))
  for (const row of rows) result[row.id] = names.get(transform(row.name))
  return result
}
function entities (p, d) {
  const out = remap(p < 477 ? Object.values(d.mobs) : d.entitiesArray, base.entitiesArray,
    name => key(name.replace(/([a-z])([A-Z])/g, '$1_$2').toLowerCase()))
  if (p < 315) {
    out[30] = base.entitiesByName.armor_stand.id
    out[99] = base.entitiesByName.iron_golem.id
  }
  return out
}
let blob = Buffer.alloc(0)
const interned = new Map()
function index (values) {
  const buf = Buffer.alloc(values.length * 2, 255)
  values.forEach((v, i) => {
    if (v != null) {
      assert(Number.isInteger(v) && v >= 0 && v < 65535)
      buf.writeUInt16LE(v, i * 2)
    }
  })
  const k = buf.toString('hex')
  if (!interned.has(k)) {
    interned.set(k, 'Map(' + blob.length + ', ' + values.length + ')')
    blob = Buffer.concat([blob, buf])
  }
  return interned.get(k)
}
const packets = new Map()
function names (d, dir) {
  const table = d.protocol.play[dir].types.packet[1][0].type[1].mappings
  const a = []
  for (const [k, v] of Object.entries(table)) a[Number(k)] = v
  const s = JSON.stringify(Array.from(a, v => v || ''))
  if (!packets.has(s)) packets.set(s, 'PACKETS_' + packets.size)
  return packets.get(s)
}
// Reuse a sibling report only inside the corresponding registry generation.
const soundReports = { 107: 110, 108: 110, 109: 110, 315: 316, 335: 340, 338: 340,
  393: 404, 401: 404, 480: 477, 490: 498, 575: 573, 736: 735, 751: 754, 753: 754, 757: 758, 761: 762 }
function sounds (p) {
  const rows = (data(soundReports[p] ?? p).soundsArray ?? []).map(s => s.name)
  // Insertions and moves from net.minecraft.data.Main --reports. The
  // minecraft-data sound lists for these releases belong to earlier patches.
  for (const [start, remove, ...names] of (soundDeltas[p === 751 || p === 753 ? 754 : p] ?? [])) {
    rows.splice(start, remove, ...names)
  }
  // minecraft-data switched to storing the wire's +1 holder id. Store
  // zero-based registry numbers on both sides and write the holder in Rust.
  return rows.map((name, id) => ({ id, name }))
}
const particleNames = {
  explode: 'poof', largeexplode: 'explosion', hugeexplosion: 'explosion_emitter', fireworksSpark: 'firework',
  wake: 'fishing', suspended: 'underwater', depthsuspend: 'underwater', magicCrit: 'enchanted_hit',
  largesmoke: 'large_smoke', spell: 'effect', instantSpell: 'instant_effect', mobSpell: 'entity_effect',
  mobSpellAmbient: 'ambient_entity_effect', witchMagic: 'witch', dripWater: 'dripping_water',
  dripLava: 'dripping_lava', angryVillager: 'angry_villager', happyVillager: 'happy_villager',
  townaura: 'mycelium', enchantmenttable: 'enchant', reddust: 'dust', snowballpoof: 'item_snowball',
  snowshovel: 'item_snowball', slime: 'item_slime', iconcrack: 'item', blockcrack: 'block',
  blockdust: 'block', droplet: 'rain', mobappearance: 'elder_guardian', dragonbreath: 'dragon_breath',
  endRod: 'end_rod', damageIndicator: 'damage_indicator', sweepAttack: 'sweep_attack',
  fallingdust: 'falling_dust', totem: 'totem_of_undying'
}
function parserNames (p) {
  let table
  const visit = value => {
    if (value && typeof value === 'object') {
      if (value.name === 'parser') table = Object.values(value.type[1].mappings)
      else Object.values(value).forEach(visit)
    }
  }
  visit(data(p).protocol.types.command_node)
  return table
}
const soundAliases = {
  'item.sweet_berries.pick_from_bush': 'block.sweet_berry_bush.pick_berries',
  'music.overworld.jungle_and_forest': 'music.overworld.jungle',
  'item.brush.brushing': 'item.brush.brushing.sand',
  'item.brush.brush_sand_completed': 'item.brush.brushing.sand.complete'
}
// Registry order in the 1.20.2 vanilla report. Earlier registries
// omit entries rather than reserving ids. 1.13.1 also added six stats.
const statKeys = [
  'leave_game', 'play_time', 'total_world_time', 'time_since_death',
  'time_since_rest', 'sneak_time', 'walk_one_cm', 'crouch_one_cm',
  'sprint_one_cm', 'walk_on_water_one_cm', 'fall_one_cm', 'climb_one_cm',
  'fly_one_cm', 'walk_under_water_one_cm', 'minecart_one_cm', 'boat_one_cm',
  'pig_one_cm', 'horse_one_cm', 'aviate_one_cm', 'swim_one_cm',
  'strider_one_cm', 'jump', 'drop', 'damage_dealt',
  'damage_dealt_absorbed', 'damage_dealt_resisted', 'damage_taken', 'damage_blocked_by_shield',
  'damage_absorbed', 'damage_resisted', 'deaths', 'mob_kills',
  'animals_bred', 'player_kills', 'fish_caught', 'talked_to_villager',
  'traded_with_villager', 'eat_cake_slice', 'fill_cauldron', 'use_cauldron',
  'clean_armor', 'clean_banner', 'clean_shulker_box', 'interact_with_brewingstand',
  'interact_with_beacon', 'inspect_dropper', 'inspect_hopper', 'inspect_dispenser',
  'play_noteblock', 'tune_noteblock', 'pot_flower', 'trigger_trapped_chest',
  'open_enderchest', 'enchant_item', 'play_record', 'interact_with_furnace',
  'interact_with_crafting_table', 'open_chest', 'sleep_in_bed', 'open_shulker_box',
  'open_barrel', 'interact_with_blast_furnace', 'interact_with_smoker', 'interact_with_lectern',
  'interact_with_campfire', 'interact_with_cartography_table', 'interact_with_loom', 'interact_with_stonecutter',
  'bell_ring', 'raid_trigger', 'raid_win', 'interact_with_anvil',
  'interact_with_grindstone', 'target_hit', 'interact_with_smithing_table'
]
function customStats (p) {
  if (p < 393) return []
  const limit = p < 477 ? 60 : p < 573 ? 71 : p < 735 ? 73 : 75
  return statKeys.map((name, dest) => ({ name, dest }))
    .filter(({ dest }) => dest < limit && (p >= 755 || dest !== 2) && (p >= 735 || dest !== 20) &&
      (p >= 401 || ![24, 25, 27, 28, 29, 42].includes(dest)))
    .map(({ name, dest }, id) => ({ id, dest, name: p < 755 && dest === 1 ? 'play_one_minute' : name }))
}
// Verify source registry numbers, independent of the destination mapping.
function audit (p, version, source) {
  const read = name => JSON.parse(fs.readFileSync(path.join(reports, version, 'generated/reports', name + '.json')))
  for (const [name, block] of Object.entries(read('blocks'))) {
    const b = source.blocksByName[name.slice(10)]
    assert.equal(b.maxStateId - b.minStateId + 1, block.states.length, version + name)
    for (const state of block.states) {
      assert.equal(pack(b, state.properties ?? {}), state.id, version + name)
    }
  }
  const check = (entries, values, kind) => {
    const ids = new Map(values.map(row => [row.name, row.id]))
    for (const [name, value] of Object.entries(entries)) {
      if (kind === 'item' && name === 'minecraft:air') continue
      assert.equal(ids.get(name.slice(10)), value.protocol_id, version + ' ' + kind + ' ' + name)
    }
  }
  if (p < 477) return check(read('items'), source.itemsArray, 'item')
  const raw = read('registries')
  const tables = { item: source.itemsArray, block: source.blocksArray, entity_type: source.entitiesArray,
    particle_type: source.particlesArray, sound_event: sounds(p), custom_stat: customStats(p) }
  for (const [kind, list] of Object.entries(tables)) check(raw['minecraft:' + kind].entries, list, kind)
}
const profiles = []
for (const [raw, version] of Object.entries(versions)) {
  const p = Number(raw)
  if (p > 764) continue
  const d = data(p)
  assert(data.versions.pc.some(v => v.minecraftVersion === version && v.version === p))
  // 1.7.2, 1.9.1 and 1.14.2 share their packet id tables with the closest
  // release in minecraft-data. Layout differences belong in the Rust codec.
  if (![4, 108, 485].includes(p)) assert.equal(d.version.version, p)
  const numeric = p <= 340
  // 1.13.1 and 1.13.2 have byte-identical block/item reports. The
  // packet table and slot encoding for 1.13.1 still belong to protocol 401.
  const registry = p === 401 ? data(404) : d
  const states = numeric ? early : blockStates(registry)
  const itemIds = items(registry, numeric)
  if (reports && !numeric) audit(p, version, registry)
  const row = {
    protocol: p, name: JSON.stringify(version), incoming: names(d, 'toClient'), outgoing: names(d, 'toServer'),
    states: index(states), blocks: index(numeric ? Array.from({ length: 256 }, (_, id) =>
      base.blocksByStateId[early[id * 16]]?.id) : remap(registry.blocksArray, base.blocksArray)),
    items: index(itemIds), entities: index(entities(p, d)),
    biomes: index(remap(d.biomesArray, base.biomesArray)),
    stats: index(customStats(p).map(s => s.dest)),
    sounds: index(remap(sounds(p), sounds(764), s => soundAliases[s] ?? s)),
    effects: index(remap(d.effectsArray || [], base.effectsArray)),
    particles: index(remap(d.particlesArray || [], base.particlesArray, name => particleNames[name.replace(/_$/, '')] ?? name))
  }
  profiles.push('    Profile {\n' + Object.entries(row).map(([k, v]) => '        ' + k + ': ' + v + ',').join('\n') + '\n    },')
}
const eggs = Object.values(data(340).mobs).flatMap(({ id, name }) => {
  const egg = base.itemsByName[key(name) + '_spawn_egg']
  const legacyName = data(210).mobs[id]?.name ?? ''
  return egg ? ['    (' + id + ', "' + legacyName + '", "' + name + '", ' + egg.id + '),'] : []
})
const lines = ['// Generated by tools/multiversion/generate.cjs using minecraft-data ' + pkg.version + ' (MIT).',
  'use super::{Map, Profile};', 'pub(super) const DATA: &[u8] = include_bytes!("ids.bin");',
  'pub(super) const SPAWN_EGGS: &[(i32, &str, &str, i32)] = &[', ...eggs, '];',
  'pub(super) const ENCHANTMENTS: &[(i32, &str)] = &[',
  ...data(340).enchantmentsArray.map(e => '    (' + e.id + ', "minecraft:' + e.name + '"),'), '];',
  'pub(super) const CUSTOM_STATS: &[&str] = &' + JSON.stringify(statKeys) + ';',
  'pub(super) const EARLY_PARTICLES: &[&str] = &' + JSON.stringify(data(47).particlesArray.map(e => e.name)) + ';',
  ...[759, 761, 764].map(p => 'pub(super) const PARSERS_' + p + ': &[&str] = &' + JSON.stringify(parserNames(p)) + ';'),
  'pub(super) const BIOMES: &[&str] = &' + JSON.stringify(base.biomesArray.map(e => 'minecraft:' + e.name)) + ';',
  'pub(super) const OBJECTS: Map = ' + index(remap(Object.entries(objects).map(([id, name]) => ({ id, name })), base.entitiesArray)) + ';']
for (const [s, n] of packets) lines.push('const ' + n + ': &[&str] = &' + s + ';')
lines.push('pub(super) static PROFILES: &[Profile] = &[', ...profiles, '];', '')
function save (name, contents) {
  const file = path.join(output, name)
  if (process.argv.includes('--check')) assert(fs.readFileSync(file).equals(Buffer.from(contents)), name + ' needs regeneration')
  else fs.writeFileSync(file, contents)
}
save('tables.rs', lines.join('\n'))
save('ids.bin', blob)
console.log('Verified', profiles.length - 1, 'source protocols and 764,', packets.size, 'packet tables,', blob.length, 'registry bytes')
