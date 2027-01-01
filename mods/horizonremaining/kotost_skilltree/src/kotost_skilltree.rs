// SPDX-License-Identifier: GPL-3.0-or-later
use super::{kst_net::KstNet,kst_server::KstServer,kst_reads::KstReads,kst_ui::KstUi,kst_player::KstPlayer,native_inventories::kst_inventory::KstInventory};
use super::kst_atlas_data::BYTES as ATLAS_DATA;
use super::kst_gems_data::BYTES as GEMS_DATA;
use super::kst_tree_data::BYTES as TREE_DATA;

    use super::Game;
    use horizon_client::hud::HudBatch;
    use horizon_client::items::ItemStack;
    use crate::game::kst_types::{
        EquipmentSlot, NativeCommand, NativeLootDrops, NativeScreenView,
        NativeServerPlayer, ServerTickPhase,
    };
    use horizon_client::text::Text;
    use std::collections::{HashMap, HashSet};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};
    use std::time::Instant;
    pub const MOD: &str = "kotost_skilltree";
    const CH_ASK: &str = "kotost_skilltree:ask";
    const CH_LEARN: &str = "kotost_skilltree:learn";
    const CH_BUY: &str = "kotost_skilltree:buy";
    const CH_STATE: &str = "kotost_skilltree:state";
    const CH_NOTE: &str = "kotost_skilltree:note";
    const CH_POINT: &str = "kotost_skilltree:point";
    const CH_BOND: &str = "kotost_skilltree:bond";
    /// Our key in an item's `minecraft:custom_data`: a crafted item's, a cooked food's or a brewed potion's bonus.
    const TAG: &str = "kotost_skilltree";
    pub(super) fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        m.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// The server's tick count (hooks read it to age what they remember).
    static TICK: AtomicU64 = AtomicU64::new(0);
    pub(super) fn now() -> u64 {
        TICK.load(Ordering::Relaxed)
    }
    /// The professions, in the order their points are saved (never reorder: a save keeps this order).
    const PROFS: [&str; 10] = [
        "alchemist",
        "blacksmith",
        "cook",
        "enchanter",
        "hunter",
        "miner",
        "farmer",
        "fisher",
        "lumberjack",
        "builder",
    ];
    const NP: usize = PROFS.len();
    const P_ALCHEMIST: usize = 0;
    const P_BLACKSMITH: usize = 1;
    const P_COOK: usize = 2;
    const P_ENCHANTER: usize = 3;
    const P_HUNTER: usize = 4;
    const P_MINER: usize = 5;
    const P_FARMER: usize = 6;
    const P_FISHER: usize = 7;
    const P_LUMBERJACK: usize = 8;
    const P_BUILDER: usize = 9;
    const PROF_RU: [&str; NP] = [
        "Алхимик",
        "Кузнец",
        "Повар",
        "Зачарователь",
        "Охотник",
        "Шахтёр",
        "Фермер",
        "Рыбак",
        "Лесоруб",
        "Строитель",
    ];
    const PROF_EN: [&str; NP] = [
        "Alchemist",
        "Blacksmith",
        "Cook",
        "Enchanter",
        "Hunter",
        "Miner",
        "Farmer",
        "Fisher",
        "Lumberjack",
        "Builder",
    ];
    fn prof_index(id: &str) -> Option<usize> {
        PROFS.iter().position(|p| *p == id)
    }
    #[derive(Clone, Copy, PartialEq)]
    #[derive(Debug)]
    enum Dc {
        Any,
        Melee,
        Projectile,
        Magic,
    }
    #[derive(Clone, PartialEq)]
    #[derive(Debug)]
    enum Cond {
        None,
        Hand(String),
        Equip(String),
        Hp(f64, f64),
        /// Gems in the worn or held items of a type: at least, at most (-1: no bound).
        Gems(String, f64, f64),
        /// Hunger points (food level): at least, at most.
        Hunger(f64, f64),
        /// How many effects are on the player: at least.
        Effects(f64),
        /// An enchanted item of the type in a hand.
        EnchHand(String),
        /// Any enchanted item worn or held.
        EnchEquip,
        /// The player's armor at least this.
        Armor(f64),
    }
    /// "For each ...": the value is multiplied by that count.
    #[derive(Clone, Copy, PartialEq)]
    #[derive(Debug)]
    enum Per {
        None,
        Hunger,
        Effect,
        Evasion,
        Armor,
        EnchArmor,
        EnchWeapon,
        EnchShield,
        EnchLvlWeapon,
    }
    /// A condition on the one hit.
    #[derive(Clone, Copy, PartialEq)]
    #[derive(Debug)]
    enum Tc {
        None,
        Poison,
        Burn,
    }
    #[derive(Clone, Copy, PartialEq)]
    #[derive(Debug)]
    enum Kind {
        Attr,
        Dmg,
        Crit,
        CritDmg,
        Evasion,
        Blocking,
        XpPerMinute,
        /// Healing on a melee hit.
        Heal,
        /// A chance (`v`) for `x` more gems from an ore.
        GemLoot,
        /// Gems put into items of type `e` are stronger by `v` (read at the anvil).
        GemPower,
        /// `v` more sockets in items of type `e` (read at the anvil).
        Sockets,
        /// Health back each second.
        Regen,
        /// Healing taken, a share more.
        InHeal,
        /// Health back on `e`: block, projectile, potion.
        HealOn,
        Stealth,
        /// Experience from `e` (ores, mobs, fishing), a share more.
        XpSrc,
        /// A chance `v` for `x` (a share) more loot from `e` (mobs, fishing).
        LootDup,
        /// A chance to get the arrow back after a hit.
        Arrow,
        /// A chance `v` to set the target on fire for `x` seconds.
        Ignite,
        Amplify,
        PerBlock,
        DrawSpeed,
        EnchReq,
        EnchFree,
        /// Brewed potions: duration and the chance of a level more (`e`: any, ben).
        PDur,
        PAmp,
        /// Food made: saturation share, health back, a buff (`e`: dmg, regen, critdmg) of `v` for `x` seconds.
        FSat,
        FHeal,
        FBuff,
        /// Repaired equipment: durability restored, a share more.
        Repair,
        /// Crafted items of type `e` get the inner bonus.
        Craft,
        /// (crafted items) durability a share more; sockets more.
        Dur,
        GSock,
        /// A chance `v` for `x` more crops or logs (`e`).
        Yield,
        /// A chance to keep hunger, bone meal; a chance of twins, a double catch, a treasure, a sapling.
        HSave,
        BmFree,
        Twins,
        DFish,
        Treasure,
        Sapling,
        /// Break speed of `e` (logs, build, stone), a share more.
        BSpeed,
        /// A chance to keep a placed block.
        NoCost,
        Replant,
        Fell,
        /// (crafted quivers) arrows more they hold.
        QCap,
        /// Ring slots more (the jewelry tab).
        RSlot,
        /// An alchemy table recipe (`e`: mix, poison), 0.5.
        Recipe,
    }
    #[derive(Clone)]
    #[derive(Debug)]
    struct Fx {
        kind: Kind,
        v: f64,
        op: u8,
        attr: String,
        dc: Dc,
        cond: Cond,
        x: f64,
        e: String,
        /// "For each gem in items of this type": the value is multiplied by that count.
        per_gem: Option<String>,
        per: Per,
        tc: Tc,
        /// A crafted item's bonus (`Craft`).
        inner: Option<Box<Fx>>,
    }
    fn parse_fx(v: &serde_json::Value) -> Option<Fx> {
        let f = |v: &serde_json::Value| v.as_f64().unwrap_or(0.0);
        let c = &v["c"];
        let e = || c["e"].as_str().unwrap_or("any").to_owned();
        let bound = |k: &str| c[k].as_f64().unwrap_or(-1.0);
        let cond = match c["k"].as_str() {
            Some("hand") => Cond::Hand(e()),
            Some("equip") => Cond::Equip(e()),
            Some("hp") => Cond::Hp(f(&c["min"]), f(&c["max"])),
            Some("gems") => Cond::Gems(e(), f(&c["min"]), f(&c["max"])),
            Some("hunger") => Cond::Hunger(bound("min"), bound("max")),
            Some("effects") => Cond::Effects(bound("min")),
            Some("ench_hand") => Cond::EnchHand(e()),
            Some("ench_equip") => Cond::EnchEquip,
            Some("attrv") => Cond::Armor(bound("min")),
            _ => Cond::None,
        };
        let kind = match v["t"].as_str()? {
            "attr" => Kind::Attr,
            "dmg" => Kind::Dmg,
            "crit" => Kind::Crit,
            "critdmg" => Kind::CritDmg,
            "evasion" => Kind::Evasion,
            "blocking" => Kind::Blocking,
            "exp_per_minute" => Kind::XpPerMinute,
            "heal" => Kind::Heal,
            "gemloot" => Kind::GemLoot,
            "gempower" => Kind::GemPower,
            "sockets" => Kind::Sockets,
            "regen" => Kind::Regen,
            "inheal" => Kind::InHeal,
            "healon" => Kind::HealOn,
            "stealth" => Kind::Stealth,
            "xpsrc" => Kind::XpSrc,
            "lootdup" => Kind::LootDup,
            "arrow" => Kind::Arrow,
            "ignite" => Kind::Ignite,
            "amplify" => Kind::Amplify,
            "per_block" => Kind::PerBlock,
            "draw_speed" => Kind::DrawSpeed,
            "enchreq" => Kind::EnchReq,
            "enchfree" => Kind::EnchFree,
            "pdur" => Kind::PDur,
            "pamp" => Kind::PAmp,
            "fsat" => Kind::FSat,
            "fheal" => Kind::FHeal,
            "fbuff" => Kind::FBuff,
            "repair" => Kind::Repair,
            "craft" => Kind::Craft,
            "dur" => Kind::Dur,
            "gsock" => Kind::GSock,
            "yield" => Kind::Yield,
            "hsave" => Kind::HSave,
            "bmfree" => Kind::BmFree,
            "twins" => Kind::Twins,
            "dfish" => Kind::DFish,
            "treasure" => Kind::Treasure,
            "sapling" => Kind::Sapling,
            "bspeed" => Kind::BSpeed,
            "nocost" => Kind::NoCost,
            "replant" => Kind::Replant,
            "fell" => Kind::Fell,
            "qcap" => Kind::QCap,
            "rslot" => Kind::RSlot,
            "recipe" => Kind::Recipe,
            _ => return None,
        };
        let dc = match v["dc"].as_str() {
            Some("melee") => Dc::Melee,
            Some("projectile") => Dc::Projectile,
            Some("magic") => Dc::Magic,
            _ => Dc::Any,
        };
        let per = match v["p"].as_str() {
            Some("hunger") => Per::Hunger,
            Some("effect") => Per::Effect,
            Some("evasion") => Per::Evasion,
            Some("armor") => Per::Armor,
            Some("ench_armor") => Per::EnchArmor,
            Some("ench_weapon") => Per::EnchWeapon,
            Some("ench_shield") => Per::EnchShield,
            Some("enchlvl_weapon") => Per::EnchLvlWeapon,
            _ => Per::None,
        };
        let tc = match v["tc"].as_str() {
            Some("poison") => Tc::Poison,
            Some("burn") => Tc::Burn,
            _ => Tc::None,
        };
        let inner = if v["in"].is_object() {
            parse_fx(&v["in"]).map(Box::new)
        } else {
            None
        };
        Some(Fx {
            kind,
            v: f(&v["v"]),
            op: v["op"].as_u64().unwrap_or(0) as u8,
            attr: v["a"].as_str().unwrap_or("").to_owned(),
            dc,
            cond,
            x: f(&v["x"]),
            e: v["e"].as_str().unwrap_or("any").to_owned(),
            per_gem: v["m"].as_str().map(str::to_owned),
            per,
            tc,
            inner,
        })
    }
    struct Skill {
        id: String,
        x: f32,
        y: f32,
        size: f32,
        frame: usize,
        icon: u32,
        start: bool,
        direct: Vec<u16>,
        long: Vec<u16>,
        one_way: Vec<u16>,
        name: [String; 2],
        lines: [Vec<(String, u8)>; 2],
        fx: Vec<Fx>,
        /// Its profession (an index into PROFS), from the id's prefix.
        prof: Option<usize>,
    }
    struct Syn {
        a: usize,
        b: usize,
        /// A third profession (a triple synergy).
        c: Option<usize>,
        need: u32,
        name: [String; 2],
        lines: [Vec<String>; 2],
    }
    struct Tree {
        skills: Vec<Skill>,
        frames: Vec<[f32; 4]>,
        bg: [f32; 4],
        /// Who each skill can be reached from (direct and long links both ways, one-way links forward).
        from: Vec<Vec<u16>>,
        syn: Vec<Syn>,
        /// The professions in the synergy tab's circle and the bottom bar: index, icon.
        ring: Vec<(usize, u32)>,
        bridge_icon: u32,
    }
    const S_SMELT: usize = 0;
    const S_FEAST: usize = 1;
    const S_ELIXIR: usize = 2;
    const S_ANVIL: usize = 3;
    const S_GATHER: usize = 4;
    const S_VEIN: usize = 5;
    const S_GARDEN: usize = 6;
    const S_SEA: usize = 7;
    const S_CARPENTRY: usize = 8;
    const S_MASONRY: usize = 9;
    const S_FORGE: usize = 10;
    const S_MYSTIC: usize = 11;
    const S_GRAND: usize = 12;
    fn tree() -> &'static Tree {
        static TREE: OnceLock<Tree> = OnceLock::new();
        TREE.get_or_init(|| parse_tree(
            TREE_DATA,
        ))
    }
    fn parse_tree(bytes: &[u8]) -> Tree {
        use serde_json::Value;
        let doc: Value = serde_json::from_slice(bytes).unwrap_or(Value::Null);
        let f = |v: &Value| v.as_f64().unwrap_or(0.0);
        let s = |v: &Value| v.as_str().unwrap_or("").to_owned();
        let rect = |v: &Value| -> [f32; 4] {
            let a = v.as_array().cloned().unwrap_or_default();
            let g = |i: usize| a.get(i).map(&f).unwrap_or(0.0) as f32;
            [g(0), g(1), g(2), g(3)]
        };
        let ids = |v: &Value| -> Vec<u16> {
            v.as_array()
                .map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as u16).collect())
                .unwrap_or_default()
        };
        let lines = |v: &Value| -> Vec<(String, u8)> {
            v.as_array()
                .map(|a| {
                    a.iter()
                        .map(|l| (
                            l[0].as_str().unwrap_or("").to_owned(),
                            l[1].as_u64().unwrap_or(0) as u8,
                        ))
                        .collect()
                })
                .unwrap_or_default()
        };
        let mut skills = Vec::new();
        for sk in doc["skills"].as_array().cloned().unwrap_or_default() {
            let id = s(&sk["id"]);
            let prof = prof_index(id.split('_').next().unwrap_or(""));
            skills
                .push(Skill {
                    x: f(&sk["x"]) as f32,
                    y: f(&sk["y"]) as f32,
                    size: f(&sk["s"]) as f32,
                    frame: sk["f"].as_u64().unwrap_or(0) as usize,
                    icon: sk["i"].as_u64().unwrap_or(0) as u32,
                    start: sk["st"].as_u64().unwrap_or(0) == 1,
                    direct: ids(&sk["d"]),
                    long: ids(&sk["l"]),
                    one_way: ids(&sk["o"]),
                    name: [s(&sk["ru"][0]), s(&sk["en"][0])],
                    lines: [lines(&sk["lru"]), lines(&sk["len"])],
                    fx: sk["fx"]
                        .as_array()
                        .map(|a| a.iter().filter_map(parse_fx).collect())
                        .unwrap_or_default(),
                    prof,
                    id,
                });
        }
        let n = skills.len();
        let mut from = vec![Vec::new(); n];
        for (i, s) in skills.iter().enumerate() {
            for &j in s.direct.iter().chain(&s.long) {
                if (j as usize) < n {
                    from[j as usize].push(i as u16);
                    from[i].push(j);
                }
            }
            for &j in &s.one_way {
                if (j as usize) < n {
                    from[j as usize].push(i as u16);
                }
            }
        }
        let texts = |v: &Value| -> Vec<String> {
            v.as_array()
                .map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_owned()).collect())
                .unwrap_or_default()
        };
        let syn = doc["syn"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|y| {
                        Some(Syn {
                            a: prof_index(y["a"].as_str()?)?,
                            b: prof_index(y["b"].as_str()?)?,
                            c: y["c"].as_str().and_then(prof_index),
                            need: y["need"].as_u64().unwrap_or(10) as u32,
                            name: [s(&y["ru"]), s(&y["en"])],
                            lines: [texts(&y["lru"]), texts(&y["len"])],
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let ring = doc["profs"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|p| Some((
                        prof_index(p["id"].as_str()?)?,
                        p["i"].as_u64().unwrap_or(0) as u32,
                    )))
                    .collect()
            })
            .unwrap_or_default();
        let frames = doc["frames"]
            .as_array()
            .map(|a| a.iter().map(&rect).collect())
            .unwrap_or_default();
        Tree {
            skills,
            frames,
            bg: rect(&doc["bg"]),
            from,
            syn,
            ring,
            bridge_icon: doc["bridge_icon"].as_u64().unwrap_or(0) as u32,
        }
    }
    /// How many professions are a player's main ones: the first classes they took. The others are side
    /// professions: anyone may learn them, their bonuses are a share (`side_share`).
    const MAIN_BRANCHES: usize = 3;
    /// The side professions' share of their bonuses (the server's config; the window hears it with the state).
    static SIDE_SHARE: AtomicU64 = AtomicU64::new(0);
    fn side_share() -> f64 {
        match SIDE_SHARE.load(Ordering::Relaxed) {
            0 => 0.33,
            b => f64::from_bits(b),
        }
    }
    /// Whether `i` can be learned next: a class (any of them), else a neighbour of a learned skill.
    fn reachable(t: &Tree, learned: &[bool], i: usize) -> bool {
        if learned.get(i).copied().unwrap_or(true) {
            return false;
        }
        t.skills[i].start || t.from[i].iter().any(|&j| learned[j as usize])
    }
    const UNLOCK: u32 = 10;
    const NONE: u16 = u16::MAX;

    #[derive(Default,Clone)]
    struct Mastery {
        choice: [u8; NP],
        paid: [u16; NP],
        goal: Option<u16>,
    }

    impl Mastery {
        fn spent(&self, n: &[u32;NP]) -> [u32;NP] {
            std::array::from_fn(|p| n[p] + u32::from(self.paid[p]))
        }
        fn save_words(&self, t: &Tree, out: &mut String) {
            if let Some(i)=self.goal.and_then(|i|t.skills.get(i as usize)) {
                out.push_str(&format!(" goal={}", i.id));
            }
            for (p,name) in PROFS.iter().enumerate() {
                if self.choice[p]!=0 {
                    out.push_str(&format!(" spec={name},{},{}",self.choice[p],self.paid[p]));
                }
            }
        }
        fn read_word(&mut self, t: &Tree, word: &str) {
            if let Some(id)=word.strip_prefix("goal=") {
                self.goal=t.skills.iter().position(|s|s.id==id).map(|i|i as u16);
            } else if let Some(s)=word.strip_prefix("spec=") {
                let mut it=s.split(',');
                if let (Some(p),Some(v @ 1..=2),Some(n),None)=(
                    it.next().and_then(prof_index),it.next().and_then(|s|s.parse::<u8>().ok()),
                    it.next().and_then(|s|s.parse::<u16>().ok()),it.next()) {
                    self.choice[p]=v;
                    self.paid[p]=n;
                }
            }
        }
        fn encode(&self, out: &mut Vec<u8>) {
            out.extend_from_slice(&self.goal.unwrap_or(NONE).to_le_bytes());
            out.extend_from_slice(&self.choice);
            for v in self.paid { out.extend_from_slice(&v.to_le_bytes()); }
        }
        fn decode(data: &[u8], total: usize) -> Self {
            let mut s=Self::default();
            if data.len()<2+3*NP { return s }
            let goal=u16::from_le_bytes([data[0],data[1]]);
            if (goal as usize)<total { s.goal=Some(goal); }
            for p in 0..NP {
                let i=2+NP+2*p;
                if data[2+p]<=2 {
                    s.choice[p]=data[2+p];
                    s.paid[p]=u16::from_le_bytes([data[i],data[i+1]]);
                }
            }
            s
        }
        // Verify the previous choice so duplicate or stale requests cannot pay twice.
        fn select(&mut self,p:usize,old:u8,next:u8,unlocked:bool,can_pay:bool) -> bool {
            if !unlocked || p>=NP || !(1..=2).contains(&next) || old==next || self.choice[p]!=old {return false}
            if old!=0 {
                if !can_pay || self.paid[p]==u16::MAX {return false}
                self.paid[p]+=1;
            }
            self.choice[p]=next;
            true
        }
    }

    fn unlocked(t:&Tree, learned:&[u16], counts:&[u32;NP], p:usize) -> bool {
        p<NP && counts[p]>=UNLOCK && learned.iter().any(|&i|{
            let s=&t.skills[i as usize]; s.start && s.prof==Some(p)
        })
    }

    #[derive(Default)]
    struct Route {
        anchor: Option<usize>,
        steps: Vec<usize>,
    }

    // Reverse breadth-first search on the same incoming links used to validate purchases.
    // The first reachable node costs one point whether it is a class or a neighbour.
    fn shortest(t:&Tree, learned:&[bool], goal:Option<u16>) -> Route {
        let Some(end)=goal.map(usize::from).filter(|&i| learned.get(i)==Some(&false)) else {
            return Route::default();
        };
        let mut next=vec![usize::MAX;t.skills.len()];
        next[end]=end;
        let mut q=std::collections::VecDeque::from([end]);
        while let Some(i)=q.pop_front() {
            if reachable(t,learned,i) {
                let anchor=t.from[i].iter().map(|&v|v as usize).find(|&v| learned[v]);
                let mut steps=vec![i];
                let mut at=i;
                while at!=end { at=next[at]; steps.push(at); }
                return Route{anchor,steps};
            }
            for &j in &t.from[i] {
                let j=j as usize;
                if next[j]==usize::MAX {
                    next[j]=i;
                    q.push_back(j);
                }
            }
        }
        Route::default()
    }

    // Names, descriptions and full-strength values. The client and server share the numbers.
    struct Branch(&'static str,&'static str,&'static str,&'static str,f64);
    const BRANCHES:[[Branch;2];NP]=[
        [Branch("Зельевар","Brewer","к длительности полезных зелий","beneficial potion duration",0.30),
         Branch("Токсиколог","Toxicologist","к шансу усилить вредное зелье","harmful potion amplification",0.20)],
        [Branch("Оружейник","Weaponsmith","к урону созданного оружия ближнего боя","damage on crafted melee weapons",0.12),
         Branch("Закалка","Tempering","к прочности созданного снаряжения","crafted equipment durability",0.30)],
        [Branch("Пекарь","Baker","к насыщению от приготовленной еды","saturation from prepared food",0.35),
         Branch("Полевой повар","Field cook","ед. здоровья от приготовленной еды","health from prepared food",2.0)],
        [Branch("Рунописец","Runesmith","к шансу усилить чары на столе","enchantment amplification",0.15),
         Branch("Книжник","Scholar","к шансу вернуть уровни за чары","chance to refund enchantment levels",0.25)],
        [Branch("Снайпер","Sharpshooter","к урону снарядов от 12 блоков","projectile damage from 12 blocks",0.25),
         Branch("Лучник","Bowyer","к скорости натяжения созданных луков и арбалетов","draw speed on crafted bows and crossbows",0.16)],
        [Branch("Старатель","Prospector","к шансу удвоить найденный самоцвет","chance to double a gem drop",0.30),
         Branch("Геолог","Geologist","к опыту из руд","experience from ores",0.50)],
        [Branch("Агроном","Agronomist","к шансу получить ещё один плод","chance of extra produce",0.20),
         Branch("Животновод","Breeder","к шансу рождения двойни","chance of twins",0.18)],
        [Branch("Промысловик","Angler","к шансу удвоить улов","chance to double the catch",0.20),
         Branch("Кладоискатель","Treasure seeker","к шансу выловить сокровище","chance to reel in treasure",0.08)],
        [Branch("Дровосек","Woodcutter","к шансу добыть ещё одно бревно","chance of an extra log",0.20),
         Branch("Лесничий","Forester","к шансу получить саженец из листвы","extra sapling chance from leaves",0.12)],
        [Branch("Зодчий","Architect","бл. к дальности работы с блоками","block interaction range",1.0),
         Branch("Монтажник","Fitter","к скорости разборки стройматериалов","building block breaking speed",0.40)],
    ];

    fn apply_mastery(t:&Tree,d:&PlayerData,main:&[bool;NP],snap:&mut Snap,want:&mut HashMap<(String,u8),f64>) {
        let n=prof_counts(&d.learned);
        for (p,&pick) in d.mastery.choice.iter().enumerate() {
            if !(1..=2).contains(&pick) || !unlocked(t,&d.learned,&n,p) {continue}
            let v=BRANCHES[p][pick as usize-1].4*share_of(main,Some(p));
            match (p,pick) {
                (P_ALCHEMIST,1)=>snap.pot_dur+=v,
                (P_ALCHEMIST,2)=>snap.harm_amp+=v,
                (P_BLACKSMITH,1)=>{
                    let mut f=simple_fx(Kind::Dmg,v);
                    f.op=1;
                    snap.craft.push(("melee_weapon".into(),f));
                }
                (P_BLACKSMITH,2)=>snap.craft.push(("any".into(),simple_fx(Kind::Dur,v))),
                (P_COOK,1)=>snap.food_sat+=v,
                (P_COOK,2)=>snap.food_heal+=v,
                (P_ENCHANTER,1)=>snap.amplify_all+=v,
                (P_ENCHANTER,2)=>snap.ench_free+=v,
                (P_HUNTER,1)=>snap.sniper=v,
                (P_HUNTER,2)=>snap.craft.push(("ranged_weapon".into(),simple_fx(Kind::DrawSpeed,v))),
                (P_MINER,1)=>snap.gem_loot.push((v,1.0)),
                (P_MINER,2)=>snap.xp_ores+=v,
                (P_FARMER,1)=>snap.crop_yield.push((v,1.0)),
                (P_FARMER,2)=>snap.twins+=v,
                (P_FISHER,1)=>snap.dfish+=v,
                (P_FISHER,2)=>snap.treasure+=v,
                (P_LUMBERJACK,1)=>snap.log_yield.push((v,1.0)),
                (P_LUMBERJACK,2)=>snap.sapling+=v,
                (P_BUILDER,1)=>*want.entry(("minecraft:block_interaction_range".into(),0)).or_default()+=v,
                (P_BUILDER,2)=>snap.build_speed=v,
                _=>{}
            }
        }
    }

    /// The main professions: those of the first classes taken, in the order learned.
    fn main_set(learned: &[u16]) -> [bool; NP] {
        let t = tree();
        let mut m = [false; NP];
        let mut n = 0;
        for &i in learned {
            let Some(s) = t.skills.get(i as usize) else { continue };
            if let (true, Some(p)) = (s.start, s.prof) {
                if n < MAIN_BRANCHES && !m[p] {
                    m[p] = true;
                    n += 1;
                }
            }
        }
        m
    }
    /// The share of a skill's bonus: full in a main profession, `side_share` in a side one.
    fn share_of(main: &[bool; NP], prof: Option<usize>) -> f64 {
        match prof {
            Some(p) if !main[p] => side_share(),
            _ => 1.0,
        }
    }
    /// Points left after paying for the learned skills: each profession pays with its own first, then with
    /// general points one for one, then with other professions' spare points two for one (the most spare first).
    fn points_left(
        earned: &[u32; NP],
        spent: &[u32; NP],
        general: u32,
    ) -> ([u32; NP], u32) {
        let mut free = [0i64; NP];
        let mut over = 0i64;
        for p in 0..NP {
            let d = earned[p] as i64 - spent[p] as i64;
            if d >= 0 {
                free[p] = d;
            } else {
                over -= d;
            }
        }
        let g = (general as i64).min(over);
        let mut need = (over - g) * 2;
        while need > 0 {
            let Some(q) = (0..NP).filter(|&q| free[q] > 0).max_by_key(|&q| free[q]) else {
                break
            };
            let take = free[q].min(need);
            free[q] -= take;
            need -= take;
        }
        (free.map(|f| f.max(0) as u32), (general as i64 - g).max(0) as u32)
    }
    /// Whether one more skill of `prof` can be paid for.
    fn can_pay(free: &[u32; NP], general: u32, prof: Option<usize>) -> bool {
        prof.is_some_and(|p| free[p] > 0) || general > 0 || free.iter().sum::<u32>() >= 2
    }
    /// Learned skills in each profession.
    fn prof_counts(learned: &[u16]) -> [u32; NP] {
        let t = tree();
        let mut n = [0u32; NP];
        for &i in learned {
            if let Some(p) = t.skills.get(i as usize).and_then(|s| s.prof) {
                n[p] += 1;
            }
        }
        n
    }
    /// The synergies lit: bit i for tree().syn[i].
    fn syn_mask(learned: &[u16]) -> u32 {
        let n = prof_counts(learned);
        let mut m = 0;
        for (i, y) in tree().syn.iter().enumerate() {
            if n[y.a] >= y.need && n[y.b] >= y.need && y.c.is_none_or(|c| n[c] >= y.need)
            {
                m |= 1 << i;
            }
        }
        m
    }
    fn has_syn(mask: u32, i: usize) -> bool {
        mask & (1 << i) != 0
    }
    /// The profession with most learned skills (None with none).
    fn main_prof(learned: &[u16]) -> Option<usize> {
        let n = prof_counts(learned);
        let best = (0..NP).max_by_key(|&p| (n[p], std::cmp::Reverse(p)))?;
        (n[best] > 0).then_some(best)
    }
    /// The sum of a kind's value over the learned skills, with no condition read (both sides).
    fn learned_sum(learned: &[u16], kind: Kind, e: Option<&str>) -> f64 {
        let t = tree();
        let main = main_set(learned);
        learned
            .iter()
            .filter_map(|&i| t.skills.get(i as usize))
            .flat_map(|s| s.fx.iter().map(move |fx| (s.prof, fx)))
            .filter(|(_, fx)| fx.kind == kind && e.is_none_or(|e| fx.e == e))
            .map(|(p, fx)| fx.v * share_of(&main, p))
            .sum()
    }
    /// What a deed gives its profession, by default (the config's `deed_<name>` changes it).
    const DEEDS: [(&str, f64); 33] = [
        ("ore_coal", 1.0),
        ("ore_copper", 1.0),
        ("ore_iron", 2.0),
        ("ore_gold", 2.0),
        ("ore_redstone", 2.0),
        ("ore_lapis", 2.0),
        ("ore_quartz", 1.0),
        ("ore_emerald", 8.0),
        ("ore_diamond", 8.0),
        ("ancient_debris", 15.0),
        ("stone", 0.05),
        ("kill_hostile", 3.0),
        ("kill_strong", 6.0),
        ("kill_boss", 100.0),
        ("kill_animal", 0.5),
        ("cook_smelt", 0.5),
        ("cook_craft", 2.0),
        ("smith_ingot", 1.0),
        ("smith_tool", 3.0),
        ("smith_armor", 4.0),
        ("smith_anvil", 5.0),
        ("brew_bottle", 1.0),
        ("enchant_level", 10.0),
        ("enchant_book", 3.0),
        ("farm_crop", 0.5),
        ("farm_melon", 1.0),
        ("farm_breed", 2.0),
        ("fish_junk", 1.0),
        ("fish_fish", 3.0),
        ("fish_treasure", 8.0),
        ("wood_log", 1.0),
        ("build_block", 0.25),
        ("netherite", 20.0),
    ];
    #[derive(Clone)]
    struct Cfg {
        /// Buying general points with experience (the 0.2 way): off unless `xp_buy = 1`.
        xp_buy: bool,
        max_points: u32,
        first_cost: u32,
        last_cost: u32,
        /// Each profession's points: how many, what the first and the last cost in deeds.
        prof_max: u32,
        prof_first: f64,
        prof_last: f64,
        deeds: HashMap<String, f64>,
        /// What a potion or a food made by another gives: a share of its maker's bonus.
        others_share: f64,
        /// A side profession's share of its bonuses.
        side_share: f64,
        bond_radius: f64,
        bond_points: f64,
        bond_speed: f64,
        bond_max: u32,
        /// By ore (`diamond`): the chance a gem drops, the lowest and the highest tier (0..5).
        gems: HashMap<String, (f64, u8, u8)>,
        /// The chance of a vacucite (it destroys the gems in an item) from emerald and diamond ores.
        vacucite: f64,
    }
    /// The ores that drop gems, cheapest first: chance, lowest tier, highest tier.
    const GEM_ORES: [(&str, f64, u8, u8); 8] = [
        ("coal", 0.01, 0, 1),
        ("copper", 0.012, 0, 1),
        ("iron", 0.02, 0, 2),
        ("gold", 0.03, 1, 2),
        ("redstone", 0.03, 1, 3),
        ("lapis", 0.035, 1, 3),
        ("emerald", 0.08, 2, 4),
        ("diamond", 0.1, 2, 5),
    ];
    const VACUCITE_CHANCE: f64 = 0.004;
    fn gem_cfg_text() -> String {
        let mut s = String::from(
            "# Gems from ores (deepslate ores too; none with Silk Touch): gem_<ore> = chance lowest_tier highest_tier\n\
         # (tiers 0..5: crumbled ... exceptional). gem_vacucite: its chance from emerald and diamond ores.\n",
        );
        for (ore, chance, lo, hi) in GEM_ORES {
            s.push_str(&format!("gem_{ore} = {chance} {lo} {hi}\n"));
        }
        s.push_str(&format!("gem_vacucite = {VACUCITE_CHANCE}\n"));
        s
    }
    fn prof_cfg_text() -> String {
        let mut s = String::from(
            "# 0.3: each profession earns its own points by its deeds (deed_<name> = what one gives).\n\
         # prof_max_points per profession; the first and the last point's cost in deeds.\n\
         prof_max_points = 40\nprof_first_cost = 10\nprof_last_cost = 300\n\
         # Buying general points with experience as in 0.2 (1 = on); max_points/first_cost/last_cost are its prices.\n\
         xp_buy = 0\n\
         # A potion or a food someone else made gives this share of its maker's bonus.\n\
         others_share = 0.8\n\
         # Any profession may be learned; the first three classes taken are the main ones. A side one gives this share.\n\
         side_share = 0.33\n\
         # A player of another profession within bond_radius blocks: both get bond_points more points and\n\
         # bond_speed more break speed, for up to bond_max such players.\n\
         bond_radius = 16\nbond_points = 0.1\nbond_speed = 0.05\nbond_max = 3\n",
        );
        for (k, v) in DEEDS {
            s.push_str(&format!("deed_{k} = {v}\n"));
        }
        s
    }
    impl Cfg {
        /// The experience points the next general point costs, having bought `bought` (xp_buy).
        fn cost(&self, bought: u32) -> u32 {
            if self.max_points <= 1 {
                return self.first_cost;
            }
            let t = bought.min(self.max_points - 1) as f64
                / (self.max_points - 1) as f64;
            (self.first_cost as f64
                + (self.last_cost as f64 - self.first_cost as f64) * t)
                .round() as u32
        }
        /// The deeds point `k` (0-based) of a profession costs.
        fn prof_cost(&self, k: u32) -> f64 {
            if self.prof_max <= 1 {
                return self.prof_first;
            }
            let t = k.min(self.prof_max - 1) as f64 / (self.prof_max - 1) as f64;
            (self.prof_first + (self.prof_last - self.prof_first) * t).round().max(1.0)
        }
        /// The points earned with `deeds`, and the deeds into the next one and what it costs (0 at the top).
        fn earned(&self, deeds: f64) -> (u32, f64, f64) {
            let mut left = deeds.max(0.0);
            let mut k = 0;
            while k < self.prof_max {
                let c = self.prof_cost(k);
                if left < c {
                    return (k, left, c);
                }
                left -= c;
                k += 1;
            }
            (k, 0.0, 0.0)
        }
        fn deed(&self, name: &str) -> f64 {
            self.deeds.get(name).copied().unwrap_or(0.0)
        }
    }
    #[derive(Default, Clone)]
    struct PlayerData {
        mastery: Mastery,
        /// General points: bought with experience in 0.1/0.2 (they paid for the skills learned then) and granted.
        bought: u32,
        learned: Vec<u16>,
        /// Each profession's deeds so far.
        deeds: [f64; NP],
    }
    /// A player's points left: by profession and general.
    struct Ledger {
        free: [u32; NP],
        general: u32,
    }
    fn ledger(cfg: &Cfg, d: &PlayerData) -> Ledger {
        let mut earned = [0u32; NP];
        for p in 0..NP {
            earned[p] = cfg.earned(d.deeds[p]).0;
        }
        let (free, general) = points_left(&earned, &d.mastery.spent(&prof_counts(&d.learned)), d.bought);
        Ledger { free, general }
    }
    impl Ledger {
        fn can_learn(&self, prof: Option<usize>) -> bool {
            can_pay(&self.free, self.general, prof)
        }
    }
    #[derive(Clone, Copy, Default)]
    #[derive(Debug)]
    struct Hit {
        kind_dmg: bool,
        crit: bool,
        critdmg: bool,
        dc_any: bool,
        dc: u8,
        v: f64,
        op: u8,
        tc: u8,
    }
    /// What a player's skills give right now, with their conditions already checked.
    #[derive(Default, Clone)]
    #[derive(Debug)]
    pub(super) struct Snap {
        evasion: f64,
        blocking: f64,
        hits: Vec<Hit>,
        /// Health back on each melee hit.
        heal: f64,
        /// (chance, how many more) gems from an ore.
        gem_loot: Vec<(f64, f64)>,
        regen: f64,
        inheal: f64,
        heal_block: f64,
        heal_proj: f64,
        heal_potion: f64,
        stealth: f64,
        xp_ores: f64,
        xp_mobs: f64,
        xp_fish: f64,
        dup_mobs: Vec<(f64, f64)>,
        dup_fish: Vec<(f64, f64)>,
        arrow: f64,
        ignite: Vec<(f64, f64)>,
        amplify_weapon: f64,
        amplify_armor: f64,
        amplify_all: f64,
        per_block: f64,
        forge_ignite: bool,
        sniper: f64,
        build_speed: f64,
        ench_req: f64,
        ench_free: f64,
        /// Potions brewed: duration share, level chance (any + beneficial).
        pub(super) pot_dur: f64,
        pub(super) pot_amp: f64,
        /// Harmful potions brewed (any + harmful): thrown, on a weapon, in a vial (0.5).
        pub(super) harm_dur: f64,
        pub(super) harm_amp: f64,
        /// Alchemy table recipes learned: mixtures, poisons (0.5).
        pub(super) mix: bool,
        pub(super) poison: bool,
        /// Food made: saturation share, health, buffs (kind 0 dmg, 1 regen, 2 critdmg; value; seconds).
        food_sat: f64,
        food_heal: f64,
        food_buffs: Vec<(u8, f64, f64)>,
        /// Crafted items: (item type, bonus).
        craft: Vec<(String, Fx)>,
        crop_yield: Vec<(f64, f64)>,
        log_yield: Vec<(f64, f64)>,
        hsave: f64,
        bmfree: f64,
        twins: f64,
        dfish: f64,
        treasure: f64,
        sapling: f64,
        nocost: f64,
        replant: bool,
        fell: bool,
        syn: u32,
        main: Option<usize>,
        bond: u32,
        sneaking: bool,
        position: [f64; 3],
        dimension: String,
        game_mode: i32,
    }
    enum Ask {
        Goal(u128,u16),
        Specialize(u128,usize,u8,u8),
        Open(u128),
        State(u128),
        Learn(u128, u16),
        Buy(u128),
        Reset(u128),
        Grant(u128, u32),
        /// Deeds for every profession (a test aid for operators).
        Deeds(u128, f64),
        /// What the server sees of a player's gems (a check for tests).
        Gems(u128),
    }
    /// What the hooks saw, done by the server at the end of its tick.
    enum Ev {
        Deed(u128, usize, f64),
        Give(u128, ItemStack),
        Xp(u128, u32),
        Levels(u128, i32),
        Heal(u128, f64),
        Smelt([i32; 3], String),
        Brewed([i32; 3]),
        Consumed(u128, ItemStack),
        Ignite(u32, i32),
        Fell(u128, String, [i32; 3], String),
        Command(String),
        Breed(String, [f64; 3]),
    }
    /// Done after the server's lock is let go (they may run hooks of ours).
    enum Act {
        Command(String),
        Give(u128, ItemStack),
        Xp(u128, u32),
        Levels(u128, i32),
        Heal(u128, f64),
        Effect(u128, String, u8, i32),
        Summon(String, String, [f64; 3]),
        Ignite(u32, i32),
        Consumed(u128, ItemStack),
    }
    struct Server {
        cfg: Cfg,
        players: HashMap<u128, PlayerData>,
        /// The attribute modifiers each player has from us: (attribute, operation) -> amount.
        applied: HashMap<u128, HashMap<(String, u8), f64>>,
        xp_carry: HashMap<u128, f64>,
        /// Timed food buffs: (kind, value, until tick).
        buffs: HashMap<u128, Vec<(u8, f64, u64)>>,
        /// The bond count each player's client was told.
        bond_sent: HashMap<u128, u32>,
        /// Furnaces whose last cook was food by a cook: their output gets the cook's mark while idle.
        furnaces: HashMap<[i32; 3], u128>,
        ticks: u64,
        dirty: bool,
        /// Attribute commands that didn't run (shown by `/skilltree gems`).
        failed_commands: u64,
        last_failure: String,
    }
    static SERVER: Mutex<Option<Server>> = Mutex::new(None);
    static ASKS: Mutex<Vec<Ask>> = Mutex::new(Vec::new());
    static EVENTS: Mutex<Vec<Ev>> = Mutex::new(Vec::new());
    /// Read by the hooks, which must not wait on the server: by player UUID and by entity id.
    static SNAPS: Mutex<Option<(HashMap<u128, Snap>, HashMap<i32, u128>)>> = Mutex::new(
        None,
    );
    /// The server's config as the hooks read it.
    static CFG: Mutex<Option<Cfg>> = Mutex::new(None);
    /// Each player's learned skills, as the hooks read them.
    static LEARNED: Mutex<Option<HashMap<u128, Vec<u16>>>> = Mutex::new(None);
    /// Who last opened a furnace or a brewing stand at a position: the one who loaded it.
    static LOADERS: Mutex<Option<HashMap<[i32; 3], u128>>> = Mutex::new(None);
    /// Blocks players placed, and when: breaking them gives no deeds and no extra loot.
    static PLACED: Mutex<Option<HashMap<[i32; 3], u64>>> = Mutex::new(None);
    /// Who broke a block where, and when (the block's experience comes after its loot).
    static BROKEN: Mutex<Option<HashMap<[i32; 3], (u128, u64)>>> = Mutex::new(None);
    /// A catch on its way: player -> tick.
    static FISHING: Mutex<Option<HashMap<u128, u64>>> = Mutex::new(None);
    /// Mobs a player hit lately (they may always fight back), and mobs that ignore a sneaking player for a while.
    static HIT: Mutex<Option<HashMap<u32, u64>>> = Mutex::new(None);
    static IGNORE: Mutex<Option<HashMap<(u32, u128), (bool, u64)>>> = Mutex::new(None);
    /// Entities with poison on them lately.
    static POISONED: Mutex<Option<HashMap<i32, u64>>> = Mutex::new(None);
    pub(super) fn with<K: std::hash::Hash + Eq, V, R>(
        m: &Mutex<Option<HashMap<K, V>>>,
        f: impl FnOnce(&mut HashMap<K, V>) -> R,
    ) -> R {
        let mut g = lock(m);
        f(g.get_or_insert_with(HashMap::new))
    }
    fn push(ev: Ev) {
        let mut e = lock(&EVENTS);
        if e.len() < 4096 {
            e.push(ev);
        }
    }
    /// The alchemy table's deeds (kotost_alchemy, 0.5): `n` bottles' worth for the alchemist.
    pub(super) fn alchemy_deed(uuid: u128, bottles: f64) {
        let per = cfg().map_or(1.0, |c| c.deed("brew_bottle"));
        push(Ev::Deed(uuid, P_ALCHEMIST, per * bottles));
    }
    /// What a potion someone else made gives of its maker's bonus.
    pub(super) fn others_share() -> f64 {
        cfg().map_or(0.8, |c| c.others_share)
    }
    pub(super) fn snap_of(uuid: u128) -> Option<Snap> {
        lock(&SNAPS).as_ref().and_then(|(s, _)| s.get(&uuid).cloned())
    }
    pub(super) fn uuid_of_entity(entity: i32) -> Option<u128> {
        lock(&SNAPS).as_ref().and_then(|(_, e)| e.get(&entity).copied())
    }
    pub(super) fn cfg() -> Option<Cfg> {
        lock(&CFG).clone()
    }
    pub(super) fn config_dir() -> std::path::PathBuf {
        horizon_client::logging::game_home().join("config")
    }
    const DEFAULT_CFG: &str = "# Kotost Skill Tree (port of Passive Skill Tree)\n\
# xp_buy: most points a player can buy, and what the first and the last one cost in experience points.\n\
max_points = 85\nfirst_cost = 10\nlast_cost = 300\n";
    fn load_server() -> Server {
        let path = config_dir().join("kotost_skilltree.txt");
        let mut text = std::fs::read_to_string(&path)
            .unwrap_or_else(|_| {
                let _ = std::fs::create_dir_all(config_dir());
                let text = format!("{DEFAULT_CFG}{}{}", gem_cfg_text(), prof_cfg_text());
                let _ = std::fs::write(&path, &text);
                text
            });
        if !text.contains("gem_") {
            text.push_str(&gem_cfg_text());
            let _ = std::fs::write(&path, &text);
        }
        if !text.contains("prof_max_points") {
            text.push_str(&prof_cfg_text());
            let _ = std::fs::write(&path, &text);
        }
        let gems = GEM_ORES
            .iter()
            .map(|&(ore, c, lo, hi)| (ore.to_owned(), (c, lo, hi)))
            .collect();
        let mut cfg = Cfg {
            xp_buy: false,
            max_points: 85,
            first_cost: 10,
            last_cost: 300,
            prof_max: 40,
            prof_first: 10.0,
            prof_last: 300.0,
            deeds: DEEDS.iter().map(|&(k, v)| (k.to_owned(), v)).collect(),
            others_share: 0.8,
            side_share: 0.33,
            bond_radius: 16.0,
            bond_points: 0.1,
            bond_speed: 0.05,
            bond_max: 3,
            gems,
            vacucite: VACUCITE_CHANCE,
        };
        for line in text.lines() {
            if line.trim_start().starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            let k = k.trim();
            if let Some(ore) = k.strip_prefix("gem_") {
                let w: Vec<f64> = v
                    .split_whitespace()
                    .filter_map(|x| x.parse().ok())
                    .collect();
                if ore == "vacucite" {
                    cfg.vacucite = w
                        .first()
                        .copied()
                        .unwrap_or(VACUCITE_CHANCE)
                        .clamp(0.0, 1.0);
                } else if let (Some(&c), Some(e)) = (w.first(), cfg.gems.get_mut(ore)) {
                    let lo = w.get(1).map_or(e.1, |&t| t.clamp(0.0, 5.0) as u8);
                    let hi = w.get(2).map_or(e.2, |&t| t.clamp(0.0, 5.0) as u8).max(lo);
                    *e = (c.clamp(0.0, 1.0), lo, hi);
                }
                continue;
            }
            let Ok(n) = v.trim().parse::<f64>() else { continue };
            if let Some(d) = k.strip_prefix("deed_") {
                if cfg.deeds.contains_key(d) {
                    cfg.deeds.insert(d.to_owned(), n.max(0.0));
                }
                continue;
            }
            match k {
                "max_points" => cfg.max_points = (n as u32).clamp(1, 2000),
                "first_cost" => cfg.first_cost = n as u32,
                "last_cost" => cfg.last_cost = n as u32,
                "prof_max_points" => cfg.prof_max = (n as u32).clamp(1, 200),
                "prof_first_cost" => cfg.prof_first = n.max(1.0),
                "prof_last_cost" => cfg.prof_last = n.max(1.0),
                "xp_buy" => cfg.xp_buy = n != 0.0,
                "others_share" => cfg.others_share = n.clamp(0.0, 1.0),
                "side_share" => cfg.side_share = n.clamp(0.01, 1.0),
                "bond_radius" => cfg.bond_radius = n.max(0.0),
                "bond_points" => cfg.bond_points = n.max(0.0),
                "bond_speed" => cfg.bond_speed = n.max(0.0),
                "bond_max" => cfg.bond_max = n.max(0.0) as u32,
                _ => {}
            }
        }
        let t = tree();
        let mut players = HashMap::new();
        let saved = std::fs::read_to_string(
                config_dir().join("kotost_skilltree_players.txt"),
            )
            .unwrap_or_default();
        for line in saved.lines() {
            let mut w = line.split_whitespace();
            let (Some(uuid), Some(bought)) = (w.next(), w.next()) else { continue };
            let (Ok(uuid), Ok(bought)) = (
                u128::from_str_radix(uuid, 16),
                bought.parse::<u32>(),
            ) else { continue };
            let mut deeds = [0.0; NP];
            let mut mastery=Mastery::default();
            let mut learned: Vec<u16> = Vec::new();
            for word in w {
                if let Some(list) = word.strip_prefix("d=") {
                    for (p, v) in list.split(',').enumerate().take(NP) {
                        deeds[p] = v.parse().unwrap_or(0.0);
                    }
                } else if let Some(i) = t.skills.iter().position(|s| s.id == word) {
                    if !learned.contains(&(i as u16)) {learned.push(i as u16);}
                } else {
                    mastery.read_word(t,word);
                }
            }
            if mastery.goal.is_some_and(|i|learned.contains(&i)) {mastery.goal=None;}
            let n=prof_counts(&learned);
            for p in 0..NP {
                if !unlocked(t,&learned,&n,p) { mastery.choice[p]=0; mastery.paid[p]=0; }
            }
            let had_deeds = deeds.iter().any(|&d| d > 0.0) || line.contains(" d=");
            let bought = if had_deeds {
                bought
            } else {
                bought.max(learned.len() as u32)
            };
            players
                .insert(
                    uuid,
                    PlayerData {
                        mastery,
                        bought,
                        learned,
                        deeds,
                    },
                );
        }
        SIDE_SHARE.store(cfg.side_share.to_bits(), Ordering::Relaxed);
        *lock(&CFG) = Some(cfg.clone());
        *lock(&LEARNED) = Some(
            players.iter().map(|(u, d)| (*u, d.learned.clone())).collect(),
        );
        Server {
            cfg,
            players,
            applied: HashMap::new(),
            xp_carry: HashMap::new(),
            buffs: HashMap::new(),
            bond_sent: HashMap::new(),
            furnaces: HashMap::new(),
            ticks: 0,
            dirty: false,
            failed_commands: 0,
            last_failure: String::new(),
        }
    }
    /// Flush outstanding profession progress before the final world save.
    pub(super) fn flush_progress() {
        if let Some(s) = lock(&SERVER).as_mut() {
            save(s);
        }
        if let Some(j) = lock(&JSTORE).as_mut() {
            if j.dirty { jewel_save(j); }
        }
    }
    fn save(s: &mut Server) {
        if !s.dirty {
            return;
        }
        let t = tree();
        let mut out = String::new();
        for (uuid, p) in &s.players {
            out.push_str(&format!("{uuid:032x} {}", p.bought));
            let d: Vec<String> = p.deeds.iter().map(|v| v.to_string()).collect();
            out.push_str(&format!(" d={}", d.join(",")));
            for &i in &p.learned {
                out.push(' ');
                out.push_str(&t.skills[i as usize].id);
            }
            p.mastery.save_words(t,&mut out);
            out.push('\n');
        }
        let _ = std::fs::create_dir_all(config_dir());
        let path = config_dir().join("kotost_skilltree_players.txt");
        let tmp = config_dir().join("kotost_skilltree_players.tmp");
        if std::fs::write(&tmp, out).is_ok() && std::fs::rename(&tmp, &path).is_ok() {
            s.dirty = false;
        }
    }
    /// `Player.totalExperience` from the level and the progress (vanilla's level curve).
    fn total_xp(level: i32, progress: f32) -> u32 {
        let l = level.max(0) as f64;
        let base = if level <= 16 {
            l * l + 6.0 * l
        } else if level <= 31 {
            2.5 * l * l - 40.5 * l + 360.0
        } else {
            4.5 * l * l - 162.5 * l + 2220.0
        };
        let next = if level <= 15 {
            2.0 * l + 7.0
        } else if level <= 30 {
            5.0 * l - 38.0
        } else {
            9.0 * l - 158.0
        };
        (base + (progress.clamp(0.0, 1.0) as f64 * next).round()).max(0.0) as u32
    }
    pub(super) fn is_ru(game: &Game<'_>, uuid: u128) -> bool {
        game.native_player_client(uuid)
            .is_some_and(|i| i.language.to_lowercase().starts_with("ru"))
    }
    pub(super) fn note(game: &mut Game<'_>, uuid: u128, ru: &str, en: &str) {
        let line = if is_ru(game, uuid) { ru } else { en };
        let _ = game.native_net_send_to_player(uuid, CH_NOTE, line.as_bytes());
    }
    /// The tree's state for a player's window: points by profession, the general points, the learned skills.
    fn send_state(game: &mut Game<'_>, s: &Server, p: &NativeServerPlayer, open: bool) {
        let d = s.players.get(&p.uuid).cloned().unwrap_or_default();
        let l = ledger(&s.cfg, &d);
        let mut out = vec![open as u8];
        out.extend_from_slice(&(l.general.min(30000) as i16).to_le_bytes());
        out.extend_from_slice(&(d.bought.min(u16::MAX as u32) as u16).to_le_bytes());
        out.extend_from_slice(&(s.cfg.max_points as u16).to_le_bytes());
        out.extend_from_slice(&s.cfg.cost(d.bought).to_le_bytes());
        out.extend_from_slice(&total_xp(p.xp_level, p.xp_progress).to_le_bytes());
        out.push(s.cfg.xp_buy as u8);
        out.extend_from_slice(&(s.cfg.prof_max as u16).to_le_bytes());
        out.extend_from_slice(&(side_share() as f32).to_le_bytes());
        for pr in 0..NP {
            let (earned, cur, need) = s.cfg.earned(d.deeds[pr]);
            out.extend_from_slice(&(earned as u16).to_le_bytes());
            out.extend_from_slice(&(cur as f32).to_le_bytes());
            out.extend_from_slice(&(need as f32).to_le_bytes());
        }
        out.extend_from_slice(&(d.learned.len() as u16).to_le_bytes());
        for i in &d.learned {
            out.extend_from_slice(&i.to_le_bytes());
        }
        d.mastery.encode(&mut out);
        let _ = game.native_net_send_to_player(p.uuid, CH_STATE, &out);
    }
    pub fn register_commands(commands: &mut Vec<NativeCommand>) {
        commands.push(NativeCommand::new("skilltree"));
        commands.push(NativeCommand::op("skilltree reset", 2));
        commands.push(NativeCommand::op("skilltree points <count:integer>", 2));
        commands.push(NativeCommand::op("skilltree deeds <count:integer>", 2));
        commands.push(NativeCommand::new("skilltree gems"));
    }
    pub fn perform_command(
        _game: &mut Game<'_>,
        player: &NativeServerPlayer,
        command: &str,
        ran: &mut bool,
    ) {
        let mut words = command.split_whitespace();
        if words.next() != Some("skilltree") {
            return;
        }
        *ran = true;
        let ask = match (words.next(), words.next()) {
            (Some("reset"), _) if player.permission >= 2 => Ask::Reset(player.uuid),
            (Some("points"), Some(n)) if player.permission >= 2 => {
                let Ok(count) = n.parse::<u32>() else { return };
                Ask::Grant(player.uuid, count)
            }
            (Some("deeds"), Some(n)) if player.permission >= 2 => {
                let Ok(count) = n.parse::<u32>() else { return };
                Ask::Deeds(player.uuid, count as f64)
            }
            (Some("gems"), _) => Ask::Gems(player.uuid),
            _ => Ask::Open(player.uuid),
        };
        lock(&ASKS).push(ask);
    }
    pub fn net_from_client(player: u128, channel: &str, data: &[u8]) {
        
        if channel == CH_JACT {
            jewel_ask(player, data);
            return;
        }
        let ask = match channel {
            CH_ASK => match data {
                [] => Ask::Open(player),
                [0] => Ask::State(player),
                [2,a,b] => Ask::Goal(player,u16::from_le_bytes([*a,*b])),
                [3,p,old,v] if (*p as usize)<NP && (1..=2).contains(v) =>
                    Ask::Specialize(player,*p as usize,*old,*v),
                _ => return,
            },
            CH_BUY => Ask::Buy(player),
            CH_LEARN if data.len() >= 2 => {
                Ask::Learn(player, u16::from_le_bytes([data[0], data[1]]))
            }
            _ => return,
        };
        let mut asks = lock(&ASKS);
        if asks.len() < 256 {
            asks.push(ask);
        }
    }
    /// A login or a respawn: their attribute modifiers are given again.
    pub fn arrived(player: u128) {
        if let Some(s) = lock(&SERVER).as_mut() {
            s.applied.remove(&player);
            s.bond_sent.remove(&player);
        }
    }
    pub(super) fn kind_of(item: &str) -> &str {
        item.rsplit(':').next().unwrap_or(item)
    }
    pub(super) fn is_type(item: &str, ty: &str) -> bool {
        if let Some(j) = jewel_kind(item) {
            return match ty {
                "ring" => j == JKind::Ring,
                "necklace" => j == JKind::Necklace,
                "quiver" => j == JKind::Quiver,
                "jewelry" => j != JKind::Quiver,
                _ => false,
            };
        }
        if matches!(ty, "ring" | "necklace" | "quiver" | "jewelry") {
            return false;
        }
        let i = kind_of(item);
        let melee = || {
            i.ends_with("_sword") || (i.ends_with("_axe") && !i.ends_with("_pickaxe"))
                || i == "trident" || i == "mace"
        };
        let ranged = || i == "bow" || i == "crossbow";
        let armor = || {
            ["_helmet", "_chestplate", "_leggings", "_boots"]
                .iter()
                .any(|s| i.ends_with(s)) || i == "turtle_helmet"
        };
        let tool = || {
            ["_pickaxe", "_shovel", "_hoe", "_axe"].iter().any(|s| i.ends_with(s))
        };
        match ty {
            "sword" => i.ends_with("_sword"),
            "axe" => i.ends_with("_axe") && !i.ends_with("_pickaxe"),
            "pickaxe" => i.ends_with("_pickaxe"),
            "shovel" => i.ends_with("_shovel"),
            "hoe" => i.ends_with("_hoe"),
            "bow" => i == "bow",
            "crossbow" => i == "crossbow",
            "trident" => i == "trident",
            "shield" => i == "shield",
            "fishing_rod" => i == "fishing_rod",
            "helmet" => i.ends_with("_helmet"),
            "chestplate" => i.ends_with("_chestplate"),
            "leggings" => i.ends_with("_leggings"),
            "boots" => i.ends_with("_boots"),
            "melee_weapon" => melee(),
            "ranged_weapon" => ranged(),
            "weapon" => melee() || ranged(),
            "armor" => armor(),
            "tool" => tool(),
            _ => melee() || ranged() || armor() || tool() || i == "shield",
        }
    }
    fn holds(game: &Game<'_>, uuid: u128, slots: &[EquipmentSlot], ty: &str) -> bool {
        slots
            .iter()
            .any(|&slot| {
                game
                    .native_player_equipment(uuid, slot)
                    .is_some_and(|s| s.count > 0 && is_type(&s.item, ty))
            })
    }
    /// What a player's conditions read, once per refresh.
    struct PCtx {
        food: f64,
        effects: f64,
        armor: f64,
        ench_armor: f64,
        ench_weapon: f64,
        ench_shield: f64,
        enchlvl_weapon: f64,
        ench_any: bool,
    }
    fn pctx(game: &mut Game<'_>, uuid: u128) -> PCtx {
        use EquipmentSlot as S;
        let food = game.native_player_food(uuid).map_or(20.0, |f| f.0 as f64);
        let effects = game.native_effects(uuid).map_or(0.0, |e| e.len() as f64);
        let armor = game.native_attribute(uuid, "minecraft:armor").map_or(0.0, |a| a.1);
        let mut c = PCtx {
            food,
            effects,
            armor,
            ench_armor: 0.0,
            ench_weapon: 0.0,
            ench_shield: 0.0,
            enchlvl_weapon: 0.0,
            ench_any: false,
        };
        for (slot, s) in worn(game, uuid) {
            let n = s.enchantments().len() as f64;
            if n > 0.0 {
                c.ench_any = true;
            }
            match slot {
                S::Head | S::Chest | S::Legs | S::Feet => c.ench_armor += n,
                S::MainHand if is_type(&s.item, "weapon") => {
                    c.ench_weapon += n;
                    c.enchlvl_weapon
                        += s.enchantments().iter().map(|e| e.1 as f64).sum::<f64>();
                }
                _ => {}
            }
            if is_type(&s.item, "shield") && matches!(slot, S::MainHand | S::OffHand) {
                c.ench_shield += n;
            }
        }
        c
    }
    fn holds_cond(game: &mut Game<'_>, p: &NativeServerPlayer, c: &Cond, x: &PCtx) -> bool {
        use EquipmentSlot as S;
        let within = |n: f64, min: f64, max: f64| {
            (min < 0.0 || n >= min) && (max < 0.0 || n <= max)
        };
        match c {
            Cond::None => true,
            Cond::Hand(ty) => holds(game, p.uuid, &[S::MainHand, S::OffHand], ty),
            Cond::Equip(ty) => {
                holds(
                    game,
                    p.uuid,
                    &[S::MainHand, S::OffHand, S::Head, S::Chest, S::Legs, S::Feet],
                    ty,
                )
            }
            Cond::Hp(min, max) => {
                let max_hp = game.native_attribute(p.uuid, "minecraft:max_health").map_or(20.0, |a| a.1);
                within(f64::from(p.health) / max_hp.max(1.0), *min, *max)
            },
            Cond::Gems(ty, min, max) => {
                within(gems_in(game, p.uuid, ty) as f64, *min, *max)
            }
            Cond::Hunger(min, max) => within(x.food, *min, *max),
            Cond::Effects(min) => x.effects >= *min,
            Cond::EnchHand(ty) => {
                [S::MainHand, S::OffHand]
                    .iter()
                    .any(|&slot| {
                        game.native_player_equipment(p.uuid, slot)
                            .is_some_and(|s| {
                                is_type(&s.item, ty) && !s.enchantments().is_empty()
                            })
                    })
            }
            Cond::EnchEquip => x.ench_any,
            Cond::Armor(min) => x.armor >= *min,
        }
    }
    /// Gives (`Some`) or takes (`None`) one of our attribute modifiers, as the game puts on an item's:
    /// a transient one (not saved with the player; given again after a login or a respawn), replaced in
    /// place. Horizon's `/attribute` can't reach a player from the console of a dedicated server, so the
    /// modifier is set on the player's body directly. Whether the player was reached.
    fn attr_command(
        game: &mut Game<'_>,
        p: &NativeServerPlayer,
        attr: &str,
        op: u8,
        amount: Option<f64>,
        why: &mut String,
    ) -> bool {
        let id = format!("kotost_skilltree:{}_{op}", kind_of(attr));
        let operation = [
            "add_value",
            "add_multiplied_base",
            "add_multiplied_total",
        ][op.min(2) as usize];
        let guest = game
            .lan
            .as_mut()
.and_then(|host|{let conn=host.hub.guests.iter().find(|g|g.uuid==p.uuid)?.conn;Some(host.hub.guests.motion_mut(conn))});let body=match guest {Some(m)=>m,
            None => game.player.as_mut(),
        };
        let Some(body) = body else {
            *why = format!("{}: no body to reach", p.name);
            return false;
        };
        match body
            .set_modifier(attr, &id, amount.unwrap_or(0.0), operation, amount.is_some())
        {
            Ok(()) => true,
            Err(e) => {
                *why = format!("{attr} {id}: {e}");
                false
            }
        }
    }
    /// Puts one bonus into a player's snapshot and wanted modifiers.
    fn add_fx(
        fx: &Fx,
        v: f64,
        want: &mut HashMap<(String, u8), f64>,
        snap: &mut Snap,
        xp: &mut f64,
    ) {
        let hit = |dmg: bool, crit: bool, critdmg: bool| Hit {
            kind_dmg: dmg,
            crit,
            critdmg,
            dc_any: fx.dc == Dc::Any,
            dc: fx.dc as u8,
            v,
            op: fx.op,
            tc: fx.tc as u8,
        };
        match fx.kind {
            Kind::Attr => *want.entry((fx.attr.clone(), fx.op)).or_default() += v,
            Kind::Evasion => snap.evasion += v,
            Kind::Blocking => snap.blocking += v,
            Kind::XpPerMinute => *xp += v,
            Kind::Heal => snap.heal += v,
            Kind::GemLoot => snap.gem_loot.push((v, fx.x)),
            Kind::GemPower
            | Kind::Sockets
            | Kind::Repair
            | Kind::BSpeed
            | Kind::Dur
            | Kind::GSock
            | Kind::QCap
            | Kind::RSlot => {}
            Kind::Dmg => snap.hits.push(hit(true, false, false)),
            Kind::Crit => snap.hits.push(hit(false, true, false)),
            Kind::CritDmg => snap.hits.push(hit(false, false, true)),
            Kind::Regen => snap.regen += v,
            Kind::InHeal => snap.inheal += v,
            Kind::HealOn => {
                match fx.e.as_str() {
                    "block" => snap.heal_block += v,
                    "projectile" => snap.heal_proj += v,
                    "potion" => snap.heal_potion += v,
                    _ => {}
                }
            }
            Kind::Stealth => snap.stealth += v,
            Kind::XpSrc => {
                match fx.e.as_str() {
                    "ores" => snap.xp_ores += v,
                    "mobs" => snap.xp_mobs += v,
                    _ => snap.xp_fish += v,
                }
            }
            Kind::LootDup if fx.e == "mobs" => snap.dup_mobs.push((v, fx.x)),
            Kind::LootDup => snap.dup_fish.push((v, fx.x)),
            Kind::Arrow => snap.arrow += v,
            Kind::Ignite => snap.ignite.push((v, fx.x)),
            Kind::Amplify => match fx.e.as_str() {
                "armor" => snap.amplify_armor += v,
                "weapon" => snap.amplify_weapon += v,
                "any" => snap.amplify_all += v,
                _ => {}
            },
            Kind::PerBlock => snap.per_block += v,
            Kind::DrawSpeed => {} // read from the actual weapon at use time
            Kind::EnchReq => snap.ench_req += v,
            Kind::EnchFree => snap.ench_free += v,
            Kind::PDur => {
                if fx.e != "harm" {
                    snap.pot_dur += v;
                }
                if fx.e != "ben" {
                    snap.harm_dur += v;
                }
            }
            Kind::PAmp => {
                if fx.e != "harm" {
                    snap.pot_amp += v;
                }
                if fx.e != "ben" {
                    snap.harm_amp += v;
                }
            }
            Kind::Recipe => {
                match fx.e.as_str() {
                    "mix" => snap.mix = true,
                    "poison" => snap.poison = true,
                    _ => {}
                }
            }
            Kind::FSat => snap.food_sat += v,
            Kind::FHeal => snap.food_heal += v,
            Kind::FBuff => {
                let k = match fx.e.as_str() {
                    "dmg" => 0,
                    "regen" => 1,
                    _ => 2,
                };
                snap.food_buffs.push((k, v, fx.x));
            }
            Kind::Craft => {
                if let Some(inner) = fx.inner.as_deref() {
                    snap.craft.push((fx.e.clone(), inner.clone()));
                }
            }
            Kind::Yield if fx.e == "logs" => snap.log_yield.push((v, fx.x.max(1.0))),
            Kind::Yield => snap.crop_yield.push((v, fx.x.max(1.0))),
            Kind::HSave => snap.hsave += v,
            Kind::BmFree => snap.bmfree += v,
            Kind::Twins => snap.twins += v,
            Kind::DFish => snap.dfish += v,
            Kind::Treasure => snap.treasure += v,
            Kind::Sapling => snap.sapling += v,
            Kind::NoCost => snap.nocost += v,
            Kind::Replant => snap.replant = true,
            Kind::Fell => snap.fell = true,
        }
    }
    /// The bonuses a crafted item carries (its maker's skills, written in when it was made).
    // The maker's modifier travels with the weapon, including when traded.
    fn draw_rate(stack: &ItemStack) -> f64 {
        if !matches!(kind_of(&stack.item), "bow" | "crossbow") {
            return 1.0;
        }
        let Some(fx) = crafted_fx(stack) else { return 1.0 };
        let bonus: f64 = fx.iter().filter(|f| f.kind == Kind::DrawSpeed).map(|f| f.v).sum();
        1.0 + bonus.clamp(0.0, 0.44)
    }

    pub(super) fn bow_ticks(stack: &ItemStack, ticks: i32) -> i32 {
        if ticks <= 0 || kind_of(&stack.item) != "bow" { return ticks }
        (ticks as f64 * draw_rate(stack)).floor() as i32
    }

    pub(super) fn charge_time(stack: &ItemStack, vanilla: u32) -> u32 {
        if kind_of(&stack.item) != "crossbow" { return vanilla }
        (vanilla as f64 / draw_rate(stack)).ceil() as u32
    }

    // One roll per newly offered enchantment. A book uses its stored levels.
    pub(super) fn amplify(player: u128, item: &mut ItemStack) {
        let Some(sn) = snap_of(player) else { return };
        let chance = sn.amplify_all + if is_type(&item.item, "armor") {
            sn.amplify_armor
        } else if is_type(&item.item, "weapon") {
            sn.amplify_weapon
        } else { 0.0 };
        if chance <= 0.0 { return }
        let mut levels = item.crafting_enchantments().to_vec();
        let mut changed = false;
        for (_, level) in &mut levels {
            if (1..255).contains(&*level) && rand01() < chance.min(1.0) {
                *level += 1;
                changed = true;
            }
        }
        if changed { item.set_crafting_enchantments(levels); }
    }

    fn distance_multiplier(sn: &Snap, target: [f64; 3]) -> f64 {
        if sn.per_block <= 0.0 { return 1.0 }
        let d = sn.position.iter().zip(target).map(|(a,b)| (a-b).powi(2)).sum::<f64>().sqrt();
        if d.is_finite() { 1.0 + (sn.per_block * d.floor()).min(1.0) } else { 1.0 }
    }

    // Opt-in regression probe. Uses copies of stacks and the test character's
    // normal learned skills. No grants, file writes or world changes.
// Explicit, local diagnostics only. No live player state is changed.
    fn audit_effects() {
        let mut tested=0;
        let mut crafted=0;
        let mut failures=Vec::new();
        let base=format!("{:?}",Snap::default());
        for (i,s) in tree().skills.iter().enumerate() {
            for f in &s.fx {
                tested+=1;
                let mut snap=Snap::default();
                let mut attrs=HashMap::new();
                let mut xp=0.;
                add_fx(f,f.v,&mut attrs,&mut snap,&mut xp);
                let mut ok=match f.kind {
                    Kind::Craft=>{
                        crafted+=1;
                        snap.craft.first().is_some_and(|(ty,inner)| {
                            ty==&f.e && inner.v.is_finite() && inner.v!=0.0 &&
                            parse_fx(&fx_json(inner)).is_some_and(|copy|copy.kind==inner.kind &&
                                copy.tc==inner.tc && copy.dc==inner.dc && copy.op==inner.op &&
                                copy.attr==inner.attr && copy.e==inner.e && copy.x==inner.x &&
                                (copy.v-inner.v).abs()<1e-10)
                        })
                    }
                    Kind::Attr=>attrs.get(&(f.attr.clone(),f.op))==Some(&f.v) && !f.attr.is_empty(),
                    Kind::XpPerMinute=>xp==f.v && xp>0.,
                    Kind::Repair|Kind::BSpeed|Kind::RSlot=>learned_sum(&[i as u16],f.kind,Some(&f.e))>0.,
                    Kind::GemPower|Kind::Sockets=>f.v>0. && (f.e=="any" ||
                        ["diamond_sword","diamond_chestplate","diamond_helmet","diamond_pickaxe",
                         "diamond_leggings","diamond_boots","shield","bow","crossbow","trident",
                         "kotost_skilltree:copper_ring","kotost_skilltree:arsonist_necklace"]
                        .iter().any(|item| is_type(item,&f.e))),
                    _=>format!("{snap:?}")!=base
                };
                ok &= f.v.is_finite() && f.x.is_finite();
                if !ok { failures.push(format!("{} {:?} {}",s.id,f.kind,f.e)); }
            }
        }
        for item in ["minecraft:splash_potion","minecraft:lingering_potion"] {
            let mut st=stack(item,1).with_potion("minecraft:poison");
            let sn=Snap{harm_dur:0.5,harm_amp:1.,..Snap::default()};
            if let Some(tag)=potion_tag(1,&sn){set_our_tag(&mut st,Some(tag));}
            let vanilla=horizon_client::brewing::contents_effects(&st);
            let improved=horizon_client::brewing::contents_effects(&thrown(Some(1),st));
            if vanilla.is_empty() || improved.len()!=vanilla.len() ||
                improved.iter().zip(vanilla).any(|(&(id,d,a),(name,base,v))| id!=name || d!=base*3/2 || a!=v+1) {
                failures.push(format!("potion {item}"));
            }
        }
        eprintln!("SKILLS_AUDIT tested={tested} crafted={crafted} failed={} {:?}",failures.len(),failures);
    }

    fn check_skills(players: &[NativeServerPlayer]) {
        static CHECK: OnceLock<bool> = OnceLock::new();
        if !*CHECK.get_or_init(|| std::env::var("KOTOST_SKILL_PROBE").as_deref() == Ok("1")) {
            return;
        }
        let Some(p) = players.first() else { return };
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let Some(sn) = snap_of(p.uuid) else { return };
            audit_effects();
            let mut bow = Some(stack("minecraft:bow",1));
            let mut cross = Some(stack("minecraft:crossbow",1));
            prepare_craft(p.uuid,&mut bow);
            prepare_craft(p.uuid,&mut cross);
            let mut sword = stack("minecraft:diamond_sword",1);
            let mut book = stack("minecraft:enchanted_book",1);
            let mut armor = stack("minecraft:diamond_boots",1);
            for (s,id) in [(&mut sword,"minecraft:sharpness"),(&mut book,"minecraft:efficiency"),(&mut armor,"minecraft:protection")] {
                s.enchant(id,1);
                amplify(p.uuid,s);
            }
            let mut target=sn.position;
            target[0]+=6.0;
            target[2]+=8.0;
            let mut hit=10.0;
            let mut cancelled=false;
            incoming(-1,"minecraft:arrow",p.entity_id,-2,target,&mut hit,&mut cancelled);
            let level=|s:&ItemStack| s.crafting_enchantments().first().map_or(0, |v| v.1);
            let speed=bow.as_ref().map_or(0,|s|bow_ticks(s,16));
            let reload=cross.as_ref().map_or(0,|s|charge_time(s,25));
            let count:usize=tree().skills.iter().map(|s|s.fx.len()).sum();
            eprintln!("SKILLS_PROBE nodes={} effects={} sword={} armor={} book={} bow={} crossbow={} damage={:.2} cancelled={} coeff={:.2}/{:.2}/{:.2}",
                tree().skills.len(),count,level(&sword),level(&armor),level(&book),speed,reload,hit,cancelled,
                sn.amplify_all,sn.amplify_weapon,sn.amplify_armor);
        });
    }

    fn crafted_fx(stack: &ItemStack) -> Option<Arc<Vec<Fx>>> {
        static CACHE: Mutex<Option<HashMap<String, Arc<Vec<Fx>>>>> = Mutex::new(None);
        let key = |k: &str| JavaString::from(k);
        let Some(Tag::Compound(c)) = stack.custom_data().and_then(|d| d.get(&key(TAG)))
        else { return None };
        let Some(Tag::String(fx)) = c.get(&key("fx")) else { return None };
        let json = fx.to_string_lossy();
        with(
            &CACHE,
            |cache| {
                if cache.len() > 512 {
                    cache.clear();
                }
                Some(
                    cache
                        .entry(json.clone())
                        .or_insert_with(|| {
                            let v: serde_json::Value = serde_json::from_str(&json)
                                .unwrap_or(serde_json::Value::Null);
                            Arc::new(
                                v
                                    .as_array()
                                    .map(|a| a.iter().filter_map(parse_fx).collect())
                                    .unwrap_or_default(),
                            )
                        })
                        .clone(),
                )
            },
        )
    }
    /// Every half second: each player's bonuses with their conditions, as attribute modifiers and the hooks' snapshot.
    fn refresh(
        game: &mut Game<'_>,
        s: &mut Server,
        players: &[NativeServerPlayer],
        acts: &mut Vec<Act>,
    ) {
        let t = tree();
        let tick = s.ticks;
        let mut snaps = HashMap::new();
        let mut by_entity = HashMap::new();
        let minute = s.ticks % 1200 == 0;
        let mains: Vec<(u128, Option<usize>, String, [f64; 3])> = players
            .iter()
            .map(|p| (
                p.uuid,
                s.players.get(&p.uuid).and_then(|d| main_prof(&d.learned)),
                p.dimension.clone(),
                p.position,
            ))
            .collect();
        let r2 = s.cfg.bond_radius * s.cfg.bond_radius;
        for p in players {
            let d = s.players.get(&p.uuid);
            let learned: &[u16] = d.map_or(&[][..], |d| d.learned.as_slice());
            let mut want: HashMap<(String, u8), f64> = HashMap::new();
            let mut snap = Snap {
                syn: syn_mask(learned),
                main: main_prof(learned),
                ..Snap::default()
            };
            let mut xp = 0.0;
            let ctx = pctx(game, p.uuid);
            let mut later: Vec<(&'static Fx, f64)> = Vec::new();
            let main = main_set(learned);
            if let Some(d)=d {apply_mastery(t,d,&main,&mut snap,&mut want);}
            let jewels = jewels_of(p.uuid, learned);
            let jewel_gems: usize = jewels
                .iter()
                .filter(|s| gem_class(&s.item).is_some())
                .map(|s| read_sockets(s).1.len())
                .sum();
            for &i in learned {
                let share = share_of(&main, t.skills[i as usize].prof);
                for fx in &t.skills[i as usize].fx {
                    if !holds_cond(game, p, &fx.cond, &ctx) {
                        continue;
                    }
                    if fx.kind == Kind::Craft && share < 1.0 {
                        if let Some(inner) = fx.inner.as_deref() {
                            let mut c = inner.clone();
                            c.v *= share;
                            snap.craft.push((fx.e.clone(), c));
                        }
                        continue;
                    }
                    let mut v = share
                        * match &fx.per_gem {
                            Some(ty) if ty == "jewelry" => fx.v * jewel_gems as f64,
                            Some(ty) => fx.v * gems_in(game, p.uuid, ty) as f64,
                            None => fx.v,
                        };
                    v
                        *= match fx.per {
                            Per::None | Per::Evasion => 1.0,
                            Per::Hunger => ctx.food,
                            Per::Effect => ctx.effects,
                            Per::Armor => ctx.armor,
                            Per::EnchArmor => ctx.ench_armor,
                            Per::EnchWeapon => ctx.ench_weapon,
                            Per::EnchShield => ctx.ench_shield,
                            Per::EnchLvlWeapon => ctx.enchlvl_weapon,
                        };
                    if fx.per == Per::Evasion {
                        later.push((fx, v));
                    } else {
                        add_fx(fx, v, &mut want, &mut snap, &mut xp);
                    }
                }
            }
            for (slot, stack) in worn(game, p.uuid) {
                if let Some(class) = gem_class(&stack.item) {
                    if slot_fits(slot, class) {
                        for g in read_sockets(&stack).1 {
                            if let Some(fx) = socket_line(&g, class)
                                .and_then(|l| l.fx.as_ref())
                            {
                                add_fx(
                                    fx,
                                    fx.v * g.pow as f64,
                                    &mut want,
                                    &mut snap,
                                    &mut xp,
                                );
                            }
                        }
                    }
                }
                if let Some(list) = crafted_fx(&stack) {
                    let fits = gem_class(&stack.item)
                        .is_some_and(|c| slot_fits(slot, c));
                    if fits {
                        for fx in list.iter() {
                            add_fx(fx, fx.v, &mut want, &mut snap, &mut xp);
                        }
                    }
                }
            }
            for stack in &jewels {
                for fx in jewel_fx(&stack.item) {
                    add_fx(fx, fx.v, &mut want, &mut snap, &mut xp);
                }
                if gem_class(&stack.item).is_some() {
                    for g in read_sockets(stack).1 {
                        if let Some(fx) = socket_line(&g, "jewelry")
                            .and_then(|l| l.fx.as_ref())
                        {
                            add_fx(
                                fx,
                                fx.v * g.pow as f64,
                                &mut want,
                                &mut snap,
                                &mut xp,
                            );
                        }
                    }
                }
                if let Some(list) = crafted_fx(stack) {
                    for fx in list.iter() {
                        add_fx(fx, fx.v, &mut want, &mut snap, &mut xp);
                    }
                }
            }
            let evasion = snap.evasion;
            for (fx, v) in later {
                add_fx(fx, v * evasion, &mut want, &mut snap, &mut xp);
            }
            if let Some(list) = s.buffs.get_mut(&p.uuid) {
                list.retain(|b| b.2 > tick);
                for &(k, v, _) in list.iter() {
                    match k {
                        0 | 3 => {
                            snap.hits
                                .push(Hit {
                                    kind_dmg: true,
                                    dc_any: true,
                                    v,
                                    op: 1,
                                    ..Hit::default()
                                })
                        }
                        1 => snap.regen += v,
                        _ => {
                            snap.hits
                                .push(Hit {
                                    critdmg: true,
                                    dc_any: true,
                                    v,
                                    ..Hit::default()
                                })
                        }
                    }
                }
            }
            if has_syn(snap.syn, S_FORGE) {
                snap.forge_ignite = true;
            }
            if has_syn(snap.syn, S_MYSTIC) {
                snap.ench_free += 0.10;
            }
            if has_syn(snap.syn, S_MASONRY) {
                *want
                    .entry(("minecraft:block_interaction_range".to_owned(), 0))
                    .or_default() += 0.5;
            }
            if let Some(mine) = snap.main {
                let n = mains
                    .iter()
                    .filter(|(u, m, dim, pos)| {
                        *u != p.uuid && m.is_some_and(|m| m != mine)
                            && *dim == p.dimension
                            && (0..3)
                                .map(|k| (pos[k] - p.position[k]).powi(2))
                                .sum::<f64>() <= r2
                    })
                    .count() as u32;
                snap.bond = n.min(s.cfg.bond_max);
            }
            if snap.bond > 0 && s.cfg.bond_speed > 0.0 {
                *want.entry(("minecraft:block_break_speed".to_owned(), 1)).or_default()
                    += snap.bond as f64 * s.cfg.bond_speed;
            }
            if s.bond_sent.get(&p.uuid) != Some(&snap.bond) {
                s.bond_sent.insert(p.uuid, snap.bond);
                let _ = game
                    .native_net_send_to_player(p.uuid, CH_BOND, &[snap.bond as u8]);
            }
            if snap.blocking > 0.0
                && !holds(
                    game,
                    p.uuid,
                    &[EquipmentSlot::MainHand, EquipmentSlot::OffHand],
                    "shield",
                )
            {
                snap.blocking = 0.0;
            }
            let first = !s.applied.contains_key(&p.uuid);
            let have = s.applied.entry(p.uuid).or_default();
            let mut given = HashMap::new();
            for (key, v) in &want {
                let old = have.get(key).copied();
                if old.is_some_and(|o| (o - v).abs() < 1e-9) {
                    given.insert(key.clone(), *v);
                    continue;
                }
                if !first || old.is_some() {
                    attr_command(game, p, &key.0, key.1, None, &mut s.last_failure);
                }
                if attr_command(game, p, &key.0, key.1, Some(*v), &mut s.last_failure) {
                    given.insert(key.clone(), *v);
                } else {
                    s.failed_commands += 1;
                }
            }
            let gone: Vec<_> = have
                .keys()
                .filter(|k| !want.contains_key(*k))
                .cloned()
                .collect();
            for key in gone {
                if !attr_command(game, p, &key.0, key.1, None, &mut s.last_failure) {
                    given.insert(key.clone(), have[&key]);
                }
            }
            *have = given;
            if minute && xp > 0.0 {
                let carry = s.xp_carry.entry(p.uuid).or_default();
                *carry += xp;
                let whole = carry.floor();
                if whole >= 1.0 {
                    *carry -= whole;
                    acts.push(Act::Xp(p.uuid, whole as u32));
                }
            }
            if tick % 10 == 0 && snap.regen > 0.0 && p.health > 0.0 {
                acts.push(Act::Heal(p.uuid, snap.regen * 0.5));
            }
            snap.sneaking = p.sneaking;
            snap.position = p.position;
            snap.dimension = p.dimension.clone();
            snap.game_mode = p.game_mode;
            if p.entity_id != 0 {
                by_entity.insert(p.entity_id, p.uuid);
            }
            snaps.insert(p.uuid, snap);
        }
        {
            let mut heal = lock(&::kotost_skilltree::HEAL);
            let m = heal.get_or_insert_with(HashMap::new);
            m.clear();
            for (entity, uuid) in &by_entity {
                if let Some(sn) = snaps.get(uuid) {
                    if sn.inheal != 0.0 {
                        m.insert(*entity as u32, (1.0 + sn.inheal).max(0.0) as f32);
                    }
                }
            }
        }
        *lock(&SNAPS) = Some((snaps, by_entity));
    }
    fn answer(
        game: &mut Game<'_>,
        s: &mut Server,
        players: &[NativeServerPlayer],
        ask: Ask,
    ) {
        let t = tree();
        let uuid = match &ask {
            Ask::Open(u)
            | Ask::State(u)
            | Ask::Buy(u)
            | Ask::Reset(u)
            | Ask::Goal(u,_) | Ask::Specialize(u,_,_,_)
            | Ask::Learn(u, _)
            | Ask::Grant(u, _)
            | Ask::Deeds(u, _)
            | Ask::Gems(u) => *u,
        };
        let Some(p) = players.iter().find(|p| p.uuid == uuid) else { return };
        let mut open = false;
        match ask {
            Ask::Open(_) => open = true,
            Ask::State(_) => {}
            Ask::Goal(_,i) => {
                let d=s.players.entry(uuid).or_default();
                if i==NONE || ((i as usize)<t.skills.len() && !d.learned.contains(&i)) {
                    d.mastery.goal=(i!=NONE).then_some(i);
                    s.dirty=true;
                }
            }
            Ask::Specialize(_,prof,old,next) => {
                let d=s.players.entry(uuid).or_default();
                if prof>=NP {return}
                let available=ledger(&s.cfg,d);
                let ready=unlocked(t,&d.learned,&prof_counts(&d.learned),prof);
                if d.mastery.select(prof,old,next,ready,available.free[prof]>0 || available.general>0) {
                    s.dirty=true;
                } else {
                    note(game,uuid,"Выбор недоступен. Проверьте ветку и очки.","Check your branch and points.");
                }
            }
            Ask::Learn(_, i) => {
                let cfg = s.cfg.clone();
                let d = s.players.entry(uuid).or_default();
                let mut learned = vec![false; t.skills.len()];
                for &l in &d.learned {
                    learned[l as usize] = true;
                }
                let prof = t.skills.get(i as usize).and_then(|s| s.prof);
                if (i as usize) >= t.skills.len() || !ledger(&cfg, d).can_learn(prof) {
                    note(
                        game,
                        uuid,
                        "Нет свободных очков этой профессии",
                        "No points of this profession left",
                    );
                } else if !reachable(t, &learned, i as usize) {
                    note(
                        game,
                        uuid,
                        "Умение не связано с изученными",
                        "This skill is not connected to a learned one",
                    );
                } else {
                    d.learned.push(i);
                    if d.mastery.goal==Some(i) {d.mastery.goal=None;}
                    with(&LEARNED, |m| m.insert(uuid, d.learned.clone()));
                    s.dirty = true;
                }
            }
            Ask::Buy(_) => {
                let d = s.players.entry(uuid).or_default();
                let cost = s.cfg.cost(d.bought);
                if !s.cfg.xp_buy {
                    note(
                        game,
                        uuid,
                        "Очки даёт работа профессии",
                        "Points come from your profession's work",
                    );
                } else if d.bought >= s.cfg.max_points {
                    note(
                        game,
                        uuid,
                        "Куплены все очки умений",
                        "Every skill point is bought",
                    );
                } else if p.game_mode != 1 && total_xp(p.xp_level, p.xp_progress) < cost
                {
                    note(
                        game,
                        uuid,
                        "Не хватает опыта",
                        "Not enough experience",
                    );
                } else if p.game_mode == 1
                    || game
                        .native_run_command(
                            &format!("experience add {} -{cost} points", p.name),
                        )
                {
                    d.bought += 1;
                    s.dirty = true;
                } else {
                    note(
                        game,
                        uuid,
                        "Сервер не смог списать опыт",
                        "The server could not take the experience",
                    );
                }
            }
            Ask::Reset(_) => {
                if let Some(d) = s.players.get_mut(&uuid) {
                    d.learned.clear();
                    d.mastery=Mastery::default();
                    with(&LEARNED, |m| m.insert(uuid, Vec::new()));
                    s.dirty = true;
                }
                let line = if is_ru(game, uuid) {
                    "Древо умений сброшено, очки возвращены."
                } else {
                    "Your skill tree has been reset."
                };
                let _ = game.native_tell(uuid, Text::literal(line).with_color(0xFFFF55));
            }
            Ask::Gems(_) => {
                let mut lines = vec![
                    format!("failed attribute commands: {} {}", s.failed_commands, s
                    .last_failure)
                ];
                for (slot, stack) in worn(game, uuid) {
                    let (cap, list) = read_sockets(&stack);
                    let ids: Vec<String> = list.iter().map(|g| g.id.clone()).collect();
                    lines
                        .push(
                            format!(
                                "{slot:?}: {} {:?} sockets {cap:?} [{}]", stack.item,
                                gem_class(& stack.item), ids.join(", ")
                            ),
                        );
                }
                for ((attr, op), v) in s.applied.get(&uuid).into_iter().flatten() {
                    lines.push(format!("given: {attr} op {op} = {v:.4}"));
                }
                if let Some(d) = s.players.get(&uuid) {
                    let d: Vec<String> = d
                        .deeds
                        .iter()
                        .zip(PROFS)
                        .map(|(v, p)| format!("{p} {v:.1}"))
                        .collect();
                    lines.push(format!("deeds: {}", d.join(", ")));
                }
                for line in lines {
                    let _ = game
                        .native_tell(uuid, Text::literal(line).with_color(0xAAAAAA));
                }
                return;
            }
            Ask::Grant(_, n) => {
                let d = s.players.entry(uuid).or_default();
                d.bought = d.bought.saturating_add(n);
                s.dirty = true;
            }
            Ask::Deeds(_, n) => {
                let d = s.players.entry(uuid).or_default();
                for v in d.deeds.iter_mut() {
                    *v += n;
                }
                s.dirty = true;
            }
        }
        send_state(game, s, p, open);
    }
    /// A deed: the points it gives (with the bond), a "+1 point" on the player's screen when one is earned.
    fn deed(
        game: &mut Game<'_>,
        s: &mut Server,
        players: &[NativeServerPlayer],
        uuid: u128,
        prof: usize,
        amount: f64,
    ) {
        if amount <= 0.0 || prof >= NP {
            return;
        }
        let bond = lock(&SNAPS)
            .as_ref()
            .and_then(|(m, _)| m.get(&uuid))
            .map_or(0, |sn| sn.bond);
        let amount = amount * (1.0 + bond as f64 * s.cfg.bond_points);
        let cfg = s.cfg.clone();
        let d = s.players.entry(uuid).or_default();
        let before = cfg.earned(d.deeds[prof]).0;
        d.deeds[prof] += amount;
        let after = cfg.earned(d.deeds[prof]).0;
        s.dirty = true;
        if after > before {
            let _ = game
                .native_net_send_to_player(
                    uuid,
                    CH_POINT,
                    &[prof as u8, (after - before).min(255) as u8],
                );
            if let Some(p) = players.iter().find(|p| p.uuid == uuid) {
                send_state(game, s, p, false);
            }
        }
    }
    fn loader(pos: [i32; 3]) -> Option<u128> {
        with(&LOADERS, |m| m.get(&pos).copied())
    }
    /// A tag value of ours on an item: the maker and their numbers.
    pub(super) fn our_tag(stack: &ItemStack) -> Option<horizon_core::nbt::Compound> {
        let Some(Tag::Compound(c)) = stack
            .custom_data()
            .and_then(|d| d.get(&JavaString::from(TAG))) else { return None };
        Some(c.clone())
    }
    pub(super) fn set_our_tag(
        stack: &mut ItemStack,
        tag: Option<horizon_core::nbt::Compound>,
    ) {
        let mut data: Compound = stack.custom_data().cloned().unwrap_or_default();
        match tag {
            Some(t) => {
                data.insert(JavaString::from(TAG), Tag::Compound(t));
            }
            None => {
                data.remove(&JavaString::from(TAG));
            }
        }
        let value = if data.is_empty() { None } else { Some(Tag::Compound(data)) };
        stack.data_mut().set_other("minecraft:custom_data", value);
    }
    pub(super) fn tag_f(c: &Compound, k: &str) -> f64 {
        c.get(&JavaString::from(k)).and_then(tag_num).unwrap_or(0.0)
    }
    pub(super) fn tag_by(c: &Compound) -> u128 {
        match c.get(&JavaString::from("by")) {
            Some(Tag::String(s)) => {
                u128::from_str_radix(&s.to_string_lossy(), 16).unwrap_or(0)
            }
            _ => 0,
        }
    }
    /// A food's mark from its cook: the bonus their skills give.
    fn food_tag(uuid: u128, sn: &Snap) -> Option<Compound> {
        if sn.food_sat == 0.0 && sn.food_heal == 0.0 && sn.food_buffs.is_empty() {
            return None;
        }
        let k = |s: &str| JavaString::from(s);
        let mut c = Compound::new();
        c.insert(k("by"), Tag::String(k(&format!("{uuid:032x}"))));
        c.insert(k("sat"), Tag::Double(sn.food_sat.to_bits()));
        c.insert(k("heal"), Tag::Double(sn.food_heal.to_bits()));
        let buffs = sn
            .food_buffs
            .iter()
            .map(|&(kind, v, secs)| {
                Tag::Compound(
                    Compound::from([
                        (k("k"), Tag::Int(kind as i32)),
                        (k("v"), Tag::Double(v.to_bits())),
                        (k("s"), Tag::Double(secs.to_bits())),
                    ]),
                )
            })
            .collect();
        c.insert(k("buffs"), Tag::List(buffs));
        Some(c)
    }
    pub(super) fn potion_tag(uuid: u128, sn: &Snap) -> Option<Compound> {
        let sea = has_syn(sn.syn, S_SEA);
        if sn.pot_dur == 0.0 && sn.pot_amp == 0.0 && sn.harm_dur == 0.0
            && sn.harm_amp == 0.0 && !sea
        {
            return None;
        }
        let k = |s: &str| JavaString::from(s);
        let mut c = Compound::new();
        c.insert(k("by"), Tag::String(k(&format!("{uuid:032x}"))));
        c.insert(k("dur"), Tag::Double(sn.pot_dur.to_bits()));
        c.insert(k("amp"), Tag::Double(sn.pot_amp.to_bits()));
        c.insert(k("hdur"), Tag::Double(sn.harm_dur.to_bits()));
        c.insert(k("hamp"), Tag::Double(sn.harm_amp.to_bits()));
        c.insert(k("sea"), Tag::Int(sea as i32));
        Some(c)
    }
    // Nutrition comes from the running game, including data-driven items.
    static FOODS: OnceLock<HashMap<Arc<str>,f64>>=OnceLock::new();
    fn food(item:&str)->Option<f64> {
        FOODS.get()?.get(item).copied()
    }
    /// Food made from crops (the farmer and the cook's synergy).
    fn from_crops(item: &str) -> bool {
        matches!(
            kind_of(item), "bread" | "baked_potato" | "beetroot_soup" | "pumpkin_pie" |
            "cookie" | "carrot" | "golden_carrot" | "potato" | "beetroot"
        )
    }
    /// What the alchemist and the cook's synergy gives for a food: effect, seconds.
    fn elixir(item: &str) -> Option<(&'static str, i32)> {
        Some(
            match kind_of(item) {
                "cooked_beef" | "cooked_porkchop" | "cooked_mutton" => {
                    ("minecraft:strength", 10)
                }
                "cooked_cod" | "cooked_salmon" | "dried_kelp" => {
                    ("minecraft:water_breathing", 20)
                }
                "golden_carrot" | "carrot" => ("minecraft:night_vision", 30),
                "bread" | "baked_potato" => ("minecraft:haste", 15),
                "sweet_berries" | "glow_berries" | "apple" => ("minecraft:speed", 10),
                "honey_bottle" => ("minecraft:regeneration", 5),
                "cooked_chicken" | "cooked_rabbit" | "rabbit_stew" => {
                    ("minecraft:jump_boost", 15)
                }
                "pumpkin_pie" | "cookie" | "mushroom_stew" | "beetroot_soup" => {
                    ("minecraft:luck", 30)
                }
                _ => return None,
            },
        )
    }
    fn harmful_effect(id:&str)->bool {
        use horizon_client::brewing;
        brewing::effect(id).is_some_and(|e|e.category==brewing::Category::Harmful)
    }
    /// Only the flying copy is modified. Preserve any extra effects and the bottle colour.
    pub(super) fn thrown(player:Option<u128>,mut item:ItemStack)->ItemStack {
        use horizon_client::brewing;
        if !matches!(&*item.item,"minecraft:splash_potion"|"minecraft:lingering_potion") ||
            our_tag(&item).is_none() {return item}
        let Some(base)=item.potion().and_then(brewing::potion) else {return item};
        let effects=splash_effects(player,&item,base.effects.to_vec());
        if effects.as_slice()==base.effects {return item}
        let mut extra=Vec::new();
        for (id,duration,level) in effects {
            extra.push(Tag::Compound(Compound::from([
                (JavaString::from("id"),Tag::String(JavaString::from(brewing::namespaced(id)))),
                (JavaString::from("duration"),Tag::Int(duration)),
                (JavaString::from("amplifier"),Tag::Int(level)),
            ])));
        }
        let color=brewing::contents_color(&item) as i32;
        let data=item.data_mut();
        data.potion=None;
        if let Some((_,Tag::List(old)))=data.potion_extra.iter_mut().find(|(k,_)|k=="custom_effects"){
            extra.append(old);
        }
        data.potion_extra.retain(|(k,_)|k!="custom_effects" && k!="custom_color");
        data.potion_extra.push(("custom_effects".into(),Tag::List(extra)));
        data.potion_extra.push(("custom_color".into(),Tag::Int(color)));
        item
    }

/// Apply the maker's skill once at impact, before the game distributes effects to targets.
    pub(super) fn splash_effects(
        player:Option<u128>, stack:&ItemStack,
        mut effects:Vec<(&'static str,i32,i32)>
    )->Vec<(&'static str,i32,i32)> {
        let Some(tag)=our_tag(stack) else {return effects};
        let share=if player==Some(tag_by(&tag)) {1.0} else {others_share()};
        for (id,duration,level) in &mut effects {
            let effect=kind_of(id);
            let harmful=harmful_effect(effect);
            let mut duration_bonus=share*tag_f(&tag,if harmful {"hdur"} else {"dur"});
            if tag_f(&tag,"sea")>0.0 && matches!(effect,"water_breathing"|"night_vision") {duration_bonus+=0.5;}
            if *duration>0 && duration_bonus.is_finite() {
                *duration=(f64::from(*duration)*(1.0+duration_bonus.clamp(0.0,10.0))).round() as i32;
            }
            let chance=share*tag_f(&tag,if harmful {"hamp"} else {"amp"});
            if chance>0.0 && rand01()<chance {
                *level=level.saturating_add(1).min(255);
            }
        }
        effects
    }

    /// A potion drunk or a food eaten: its maker's bonus (theirs in full, another's in part), or the eater's own.
    fn consumed(
        game: &mut Game<'_>,
        s: &mut Server,
        uuid: u128,
        stack: &ItemStack,
        acts: &mut Vec<Act>,
    ) {
        let own = snap_of(uuid).unwrap_or_default();
        let tag = our_tag(stack);
        let share = |by: u128| if by == uuid { 1.0 } else { s.cfg.others_share };
        if &*stack.item == "minecraft:potion" {
            let (dur, amp, sea) = match &tag {
                Some(c) => {
                    let sh = share(tag_by(c));
                    (tag_f(c, "dur") * sh, tag_f(c, "amp") * sh, tag_f(c, "sea") > 0.0)
                }
                None => (own.pot_dur, own.pot_amp, has_syn(own.syn, S_SEA)),
            };
            if own.heal_potion > 0.0 {
                acts.push(Act::Heal(uuid, own.heal_potion));
            }
            if has_syn(own.syn, S_GRAND) {
                let until = s.ticks + 600;
                let buffs=s.buffs.entry(uuid).or_default();
                buffs.retain(|b| b.0!=3);
                buffs.push((3, 0.10, until));
            }
            
            let Some(potion) = stack.potion() else { return };
            let Some(def)=horizon_client::brewing::potion(potion) else {return};
            let have = game.native_effects(uuid).unwrap_or_default();
            for e in have
                .iter()
                .filter(|e| {
                    !harmful_effect(&e.id)
                })
            {
                let Some(&(_,base_ticks,base_level))=def.effects.iter().find(|(id,_,_)|kind_of(id)==kind_of(&e.id)) else {continue};
                if base_ticks<=0 || e.duration>base_ticks || i32::from(e.amplifier)>base_level {continue;}
                let mut d = dur;
                if sea
                    && (e.id == "minecraft:water_breathing"
                        || e.id == "minecraft:night_vision")
                {
                    d += 0.5;
                }
                if has_syn(own.syn, S_MYSTIC) {
                    d += 0.25;
                }
                if e.duration < 0 {
                    continue;
                }
                let ticks = (e.duration as f64 * (1.0 + d)).round() as i32;
                let level = e.amplifier.saturating_add((amp > 0.0 && rand01() < amp) as u8);
                if ticks != e.duration || level != e.amplifier {
                    acts.push(Act::Effect(uuid, e.id.clone(), level, ticks));
                }
            }
            return;
        }
        let Some(base_sat) = food(&stack.item) else { return };
        let (sat, heal, buffs, sh) = match &tag {
            Some(c) => {
                let sh = share(tag_by(c));
                let mut buffs = Vec::new();
                if let Some(Tag::List(list)) = c.get(&JavaString::from("buffs")) {
                    for b in list {
                        if let Tag::Compound(b) = b {
                            buffs
                                .push((tag_f(b, "k") as u8, tag_f(b, "v"), tag_f(b, "s")));
                        }
                    }
                }
                (tag_f(c, "sat"), tag_f(c, "heal"), buffs, sh)
            }
            None => (own.food_sat, own.food_heal, own.food_buffs.clone(), 1.0),
        };
        let mut sat = sat * sh;
        if has_syn(own.syn, S_GARDEN) && from_crops(&stack.item) {
            sat += 0.2;
        }
        if sat > 0.0 {
            if let Some((level, saturation, exhaustion)) = game.native_player_food(uuid)
            {
                let more = (base_sat * sat) as f32;
                let _ = game
                    .native_set_player_status(
                        uuid,
                        None,
                        Some((level, (saturation + more).min(level as f32), exhaustion)),
                        None,
                    );
            }
        }
        if heal > 0.0 {
            acts.push(Act::Heal(uuid, heal * sh));
        }
        let until = s.ticks;
        let list = s.buffs.entry(uuid).or_default();
        for (k, v, secs) in buffs {
            list.push((k, v * sh, until + (secs * 20.0) as u64));
        }
        if has_syn(own.syn, S_ELIXIR) && rand01() < 0.3 {
            if let Some((effect, secs)) = elixir(&stack.item) {
                acts.push(Act::Effect(uuid, effect.to_owned(), 0, secs * 20));
            }
        }
    }
    /// A furnace's food output: the cook's mark while the furnace is idle (nothing more to cook), none while it cooks
    /// (a marked stack in the output would stop the next item from joining it).
    fn mark_furnaces(game: &mut Game<'_>, s: &mut Server) {
        use horizon_client::containers::BlockEntity;
        let snaps = lock(&SNAPS).as_ref().map(|(m, _)| m.clone()).unwrap_or_default();
        s.furnaces
            .retain(|pos, cook| {
                let Some(BlockEntity::Furnace(f)) = game
                    .world
                    .block_entities
                    .get_mut(&(pos[0], pos[1], pos[2])) else {
                    return false;
                };
                let idle = f.items[0].is_none();
                let Some(out) = f.items[2].as_mut() else { return !idle };
                let marked = our_tag(out).is_some();
                if idle && !marked && food(&out.item).is_some() {
                    if let Some(tag) = snaps
                        .get(&*cook)
                        .and_then(|sn| food_tag(*cook, sn))
                    {
                        set_our_tag(out, Some(tag));
                    }
                    return false;
                }
                if !idle && marked {
                    set_our_tag(out, None);
                }
                true
            });
    }
    fn bottles_marked(game: &mut Game<'_>, pos: [i32; 3], tag: Option<Compound>) -> u32 {
        use horizon_client::containers::BlockEntity;
        let Some(BlockEntity::Brewing(b)) = game
            .world
            .block_entities
            .get_mut(&(pos[0], pos[1], pos[2])) else { return 0 };
        let mut n = 0;
        for slot in b.items.iter_mut().take(3) {
            if let Some(st) = slot.as_mut() {
                n += 1;
                if let Some(t) = &tag {
                    set_our_tag(st, Some(t.clone()));
                }
            }
        }
        n
    }
    /// A tree felled from a log a sneaking lumberjack chopped: the logs above, up to 32.
    fn fell(game: &mut Game<'_>, log: &str, from: [i32; 3]) -> Vec<[i32; 3]> {
        let mut found = Vec::new();
        let mut seen: HashSet<[i32; 3]> = HashSet::new();
        let mut queue = vec![from];
        seen.insert(from);
        while let Some(p) = queue.pop() {
            for dx in -1..=1 {
                for dz in -1..=1 {
                    for dy in 0..=1 {
                        let q = [p[0] + dx, p[1] + dy, p[2] + dz];
                        if q[1] < from[1] || !seen.insert(q) || found.len() >= 32 {
                            continue;
                        }
                        if kind_of(&game.block_name(q)) == log {
                            found.push(q);
                            queue.push(q);
                        }
                    }
                }
            }
        }
        found
    }
    fn server_tick(game: &mut Game<'_>) {
        FOODS.get_or_init(|| game.res.items().items.iter().filter_map(|(id,info)| {
            info.food.map(|(_,sat)| (id.clone(),f64::from(sat)))
        }).collect());
        TICK.fetch_add(1, Ordering::Relaxed);
        {
            let mut active=lock(&BURNING);
            let ids=active.get_or_insert_with(HashSet::new);
            ids.clear();
            ids.extend(game.mobs.iter().filter(|m|m.fire_ticks>0).map(|m|m.id));
            drop(active);
            with(&POISONED, |poison| {
                poison.clear();
                for m in &game.mobs {
                    if m.has_effect("minecraft:poison") {poison.insert(m.id as i32, now());}
                }
            });
        }
        jewel_tick(game);
        
        let asks: Vec<Ask> = std::mem::take(&mut *lock(&ASKS));
        let events: Vec<Ev> = std::mem::take(&mut *lock(&EVENTS));
        let mut acts: Vec<Act> = Vec::new();
        {
            let mut guard = lock(&SERVER);
            let s = guard.get_or_insert_with(load_server);
            s.ticks += 1;
            let due = s.ticks % 10 == 0;
            if !asks.is_empty() || !events.is_empty() || due {
                let mut players = game.classic_server_players();
                let asked = !asks.is_empty();
                let decisions = asks.iter().any(|a| !matches!(a, Ask::State(_) | Ask::Open(_) | Ask::Gems(_)));
                for ask in asks {
                    answer(game, s, &players, ask);
                }
                let cfg = s.cfg.clone();
                for ev in events {
                    match ev {
                        Ev::Deed(u, p, a) => deed(game, s, &players, u, p, a),
                        Ev::Give(u, st) => acts.push(Act::Give(u, st)),
                        Ev::Xp(u, n) => acts.push(Act::Xp(u, n)),
                        Ev::Levels(u, n) => acts.push(Act::Levels(u, n)),
                        Ev::Heal(u, h) => acts.push(Act::Heal(u, h)),
                        Ev::Ignite(e, t) => acts.push(Act::Ignite(e, t)),
                        Ev::Command(c) => acts.push(Act::Command(c)),
                        Ev::Consumed(u, st) => acts.push(Act::Consumed(u, st)),
                        Ev::Smelt(pos, result) => {
                            let Some(who) = loader(pos) else { continue };
                            if food(&result).is_some() {
                                deed(
                                    game,
                                    s,
                                    &players,
                                    who,
                                    P_COOK,
                                    cfg.deed("cook_smelt"),
                                );
                                s.furnaces.insert(pos, who);
                            } else if result.ends_with("_ingot")
                                || result.ends_with("netherite_scrap")
                            {
                                deed(
                                    game,
                                    s,
                                    &players,
                                    who,
                                    P_BLACKSMITH,
                                    cfg.deed("smith_ingot"),
                                );
                            }
                        }
                        Ev::Brewed(pos) => {
                            let who = loader(pos);
                            let tag = who
                                .and_then(|u| snap_of(u).and_then(|sn| potion_tag(u, &sn)));
                            let n = bottles_marked(game, pos, tag);
                            if let Some(u) = who {
                                deed(
                                    game,
                                    s,
                                    &players,
                                    u,
                                    P_ALCHEMIST,
                                    cfg.deed("brew_bottle") * n as f64,
                                );
                            }
                        }
                        Ev::Fell(u, dim, from, log) => {
                            if dim != "minecraft:overworld" && !dim.is_empty()
                                && dim != game.dim.id()
                            {
                                continue;
                            }
                            let logs = fell(game, &log, from);
                            for q in &logs {
                                acts.push(
                                    Act::Command(
                                        format!(
                                            "setblock {} {} {} minecraft:air destroy", q[0], q[1], q[2]
                                        ),
                                    ),
                                );
                            }
                            deed(
                                game,
                                s,
                                &players,
                                u,
                                P_LUMBERJACK,
                                cfg.deed("wood_log") * logs.len() as f64,
                            );
                        }
                        Ev::Breed(kind, at) => {
                            let near = players
                                .iter()
                                .map(|p| (
                                    p.uuid,
                                    (0..3)
                                        .map(|k| (p.position[k] - at[k]).powi(2))
                                        .sum::<f64>(),
                                    p.dimension.clone(),
                                ))
                                .filter(|x| x.1 <= 64.0)
                                .min_by(|a, b| a.1.total_cmp(&b.1));
                            if let Some((u, _, dim)) = near {
                                deed(
                                    game,
                                    s,
                                    &players,
                                    u,
                                    P_FARMER,
                                    cfg.deed("farm_breed"),
                                );
                                if snap_of(u).is_some_and(|sn| rand01() < sn.twins) {
                                    acts.push(Act::Summon(dim, kind, at));
                                }
                            }
                        }
                    }
                }
                if decisions {
                    save(s);
                }
                if asked {
                    players = game.classic_server_players();
                }
                if due || asked {
                    refresh(game, s, &players, &mut acts);
                    check_skills(&players);
                }
                if due && !s.furnaces.is_empty() {
                    mark_furnaces(game, s);
                }
            }
            if s.ticks % 200 == 0 {
                save(s);
                let t = now();
                with(&PLACED, |m| m.retain(|_, at| t.saturating_sub(*at) < 12000));
                with(&BROKEN, |m| m.retain(|_, at| t.saturating_sub(at.1) < 40));
                with(&HIT, |m| m.retain(|_, at| t.saturating_sub(*at) < 400));
                with(&IGNORE, |m| m.retain(|_, at| at.1 > t));
                with(&POISONED, |m| m.retain(|_, at| t.saturating_sub(*at) < 60));
                with(&FISHING, |m| m.retain(|_, at| t.saturating_sub(*at) < 40));
            }
        }
        for act in acts {
            run_act(game, act);
        }
    }
    fn run_act(game: &mut Game<'_>, act: Act) {
        match act {
            Act::Command(c) => {
                let _ = game.native_run_command(&c);
            }
            Act::Give(u, st) => {
                let _ = game.classic_give_stack(u, st);
            }
            Act::Xp(u, n) => {
                let _ = game.native_give_experience(u, n);
            }
            Act::Levels(u, n) => {
                let _ = game.native_give_levels(u, n);
            }
            Act::Heal(u, h) => {
                let Some(p) = game
                    .classic_server_players()
                    .into_iter()
                    .find(|p| p.uuid == u)
                    .or_else(|| game.classic_acting_player()) else {
                    return;
                };
                if p.uuid != u || p.health <= 0.0 {
                    return;
                }
                let max = game
                    .native_attribute(u, "minecraft:max_health")
                    .map_or(20.0, |a| a.1) as f32;
                let to = (p.health + h as f32).min(max);
                if to > p.health {
                    let _ = game.native_set_player_status(u, Some(to), None, None);
                }
            }
            Act::Effect(u, id, amplifier, duration) => {
                let e = super::kst_player::NativeEffect {
                    id,
                    amplifier,
                    duration,
                    ambient: false,
                    particles: true,
                };
                let _ = game.native_add_effect(u, &e);
            }
            Act::Summon(dim, kind, at) => {
                let k = |s: &str| JavaString::from(s);
                let nbt = Compound::from([(k("Age"), Tag::Int(-24000))]);
                let _ = game.summon(&dim, &kind, at, nbt);
            }
            Act::Ignite(entity, ticks) => {
                if let Some(m) = game.mobs.iter_mut().find(|m| m.id == entity) {
                    m.fire_ticks = m.fire_ticks.max(ticks);
                }
            }
            Act::Consumed(u, st) => {
                let mut guard = lock(&SERVER);
                if let Some(s) = guard.as_mut() {
                    let mut acts = Vec::new();
                    consumed(game, s, u, &st, &mut acts);
                    drop(guard);
                    for a in acts {
                        run_act(game, a);
                    }
                }
            }
        }
    }
    pub(super) fn rand01() -> f64 {
        static SEED: Mutex<u64> = Mutex::new(0);
        let mut s = lock(&SEED);
        if *s == 0 {
            *s = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0x9E3779B97F4A7C15) | 1;
        }
        *s ^= *s << 13;
        *s ^= *s >> 7;
        *s ^= *s << 17;
        (*s >> 11) as f64 / (1u64 << 53) as f64
    }
    /// `count` more with chance `c` each (a share `x`: +100% is one more of each).
    fn rolls(list: &[(f64, f64)]) -> f64 {
        list.iter().filter(|(c, _)| rand01() < *c).map(|(_, x)| *x).sum()
    }
    fn boost(snap: &Snap, dc: Dc, poisoned: bool, burning: bool, amount: &mut f32) {
        let fits = |h: &Hit| {
            (h.dc_any || h.dc == dc as u8)
                && match h.tc {
                    1 => poisoned,
                    2 => burning,
                    _ => true,
                }
        };
        let (mut add, mut mul, mut chance, mut crit) = (0.0, 0.0, 0.0, 0.0);
        for h in snap.hits.iter().filter(|h| fits(h)) {
            if h.kind_dmg {
                if h.op == 0 { add += h.v } else { mul += h.v }
            } else if h.crit {
                chance += h.v;
            } else if h.critdmg {
                crit += h.v;
            }
        }
        let mut out = (*amount as f64 + add) * (1.0 + mul);
        if chance > 0.0 && rand01() < chance {
            out *= 1.5 + crit;
        }
        if out.is_finite() {
            *amount = out.max(0.0) as f32;
        }
    }
    fn poisoned(entity: i32) -> bool {
        with(
            &POISONED,
            |m| m.get(&entity).is_some_and(|t| now().saturating_sub(*t) < 50),
        )
    }
    /// `native_living_incoming_damage_v2` (server): the acting player's melee hit on a mob.
    static BURNING: Mutex<Option<HashSet<u32>>> = Mutex::new(None);
    fn melee(uuid:u128,snap:&Snap,entity:i32,amount:&mut f32) {
        let burning=lock(&BURNING).as_ref().is_some_and(|ids|ids.contains(&(entity as u32)));
        boost(snap,Dc::Melee,poisoned(entity),burning,amount);
        if entity>0 && *amount>0.0 {
            with(&HIT, |m| m.insert(entity as u32,now()));
            if snap.forge_ignite && rand01()<0.08 {push(Ev::Ignite(entity as u32,80));}
            for &(chance,seconds) in &snap.ignite {
                if rand01()<chance {
                    push(Ev::Ignite(entity as u32,(seconds*20.0) as i32));
                    break;
                }
            }
        }
        if snap.heal>0.0 && *amount>0.0 { push(Ev::Heal(uuid,snap.heal)); }
    }
    /// `native_living_incoming_damage` (server): a player's projectile or magic, and a hit on a player.
    pub fn incoming(
        entity: i32,
        damage_type: &str,
        causing: i32,
        direct: i32,
        target: [f64;3],
        amount: &mut f32,
        canceled: &mut bool,
    ) {
        if *canceled { return; }
        let (victim, attacker) = {
            let guard = lock(&SNAPS);
            let Some((snaps, by_entity)) = guard.as_ref() else { return };
            let of = |id: i32| {
                by_entity.get(&id).and_then(|u| snaps.get(u).map(|s| (*u, s.clone())))
            };
            (
                of(entity),
                if causing != 0 && causing != entity { of(causing) } else { None },
            )
        };
        if let Some((uuid, v)) = &victim {
            let attack = (causing != 0 || direct != 0) && causing != entity;
            if attack && rand01() * 100.0 < v.evasion {
                *canceled = true;
                return;
            }
            if attack && rand01() * 100.0 < v.blocking {
                *canceled = true;
                if v.heal_block > 0.0 {
                    push(Ev::Heal(*uuid, v.heal_block));
                }
                return;
            }
        }
        if let Some((uuid, a)) = attacker {
            let ty = kind_of(damage_type);
            // A single common damage event handles melee and ranged hits.
            let distance = distance_multiplier(&a,target);
            let dc = if ty.contains("magic") {
                Dc::Magic
            } else if [
                "arrow",
                "trident",
                "thrown",
                "fireball",
                "projectile",
                "firework",
            ]
                .iter()
                .any(|k| ty.contains(k))
            {
                Dc::Projectile
            } else {
                if matches!(ty, "player_attack" | "mace_smash" | "spear" | "player_spear") {
                    melee(uuid,&a,entity,amount);
                    *amount *= distance as f32;
                }
                return;
            };
            let burning=lock(&BURNING).as_ref().is_some_and(|ids|ids.contains(&(entity as u32)));
            boost(&a, dc, poisoned(entity), burning, amount);
            if dc==Dc::Projectile && entity>0 && *amount>0.0 {
                for &(chance,seconds) in &a.ignite {
                    if rand01()<chance {
                        push(Ev::Ignite(entity as u32,(seconds*20.0) as i32));
                        break;
                    }
                }
            }
            if dc==Dc::Projectile && a.sniper>0.0 {
                let d2=a.position.iter().zip(target).map(|(x,y)|(x-y).powi(2)).sum::<f64>();
                if d2.is_finite() && d2>=144.0 {*amount*=(1.0+a.sniper) as f32;}
            }
            *amount *= distance as f32;
            if entity > 0 {
                with(&HIT, |m| m.insert(entity as u32, now()));
            }
            if dc == Dc::Projectile {
                if a.heal_proj > 0.0 {
                    push(Ev::Heal(uuid, a.heal_proj));
                }
                if ty.contains("arrow") && a.arrow > 0.0 && rand01() < a.arrow {
                    push(Ev::Give(uuid, stack("minecraft:arrow", 1)));
                }
            }
        }
    }
    pub(super) fn stack(item: &str, count: u32) -> ItemStack {
        ItemStack {
            item: item.into(),
            count,
            damage: 0,
            extra: None,
        }
    }
    /// `native_living_change_target` (server): a mob picks a player. Stealth: now and then it doesn't notice
    /// them for ten seconds (sneaking doubles the chance); a mob they hit always fights back.
    pub fn change_target(entity: u32, target: Option<u128>, cancel: &mut bool) {
        let Some(uuid) = target else { return };
        let Some(snap) = snap_of(uuid) else { return };
        if snap.stealth <= 0.0
            || with(
                &HIT,
                |m| m.get(&entity).is_some_and(|t| now().saturating_sub(*t) < 200),
            )
        {
            return;
        }
        let t = now();
        let hidden = with(
            &IGNORE,
            |m| {
                let e = m.entry((entity, uuid)).or_insert((false, 0));
                if e.1 <= t {
                    let chance = (snap.stealth / 100.0
                        * if snap.sneaking { 2.0 } else { 1.0 })
                        .min(0.85);
                    *e = (rand01() < chance, t + 200);
                }
                e.0
            },
        );
        if hidden {
            *cancel = true;
        }
    }
    /// `native_apply_effect_tick`: who carries poison now.
    pub fn effect_tick(effect: &str, entity: Option<i32>) {
        if let (Some(e), true) = (entity, effect == "minecraft:poison") {
            with(&POISONED, |m| m.insert(e, now()));
        }
    }
    /// `native_break_speed` (both sides): logs, building blocks, stone faster for who has the skills.
    pub fn break_speed(
        game: &Game<'_>,
        state: horizon_world::registry::BlockStateId,
        speed: &mut f32,
    ) {
        let Some(p) = game.classic_acting_player() else { return };
        let learned = learned_of(p.uuid);
        if learned.is_empty() {
            return;
        }
        let name = game.res.facts().get(state).name.to_string();
        let b = kind_of(&name);
        let log = b.ends_with("_log") || b.ends_with("_stem") || b.ends_with("_wood")
            || b.ends_with("_hyphae");
        let stone = matches!(
            b, "stone" | "cobblestone" | "deepslate" | "cobbled_deepslate" | "andesite" |
            "diorite" | "granite" | "tuff" | "blackstone" | "basalt" | "calcite"
        );
        let build = b.ends_with("_planks") || b.ends_with("bricks")
            || b.ends_with("_slab") || b.ends_with("_stairs") || b.ends_with("_wall")
            || b.ends_with("_fence") || b.ends_with("glass") || b.ends_with("glass_pane")
            || b.ends_with("_wool") || b.ends_with("_concrete")
            || b.ends_with("terracotta");
        let mut more = 0.0;
        if log {
            more += learned_sum(&learned, Kind::BSpeed, Some("logs"));
        }
        if build {
            more += learned_sum(&learned, Kind::BSpeed, Some("build"));
            more+=snap_of(p.uuid).map_or(0.0,|s|s.build_speed);
        }
        if stone && has_syn(syn_mask(&learned), S_MASONRY) {
            more += 0.2;
        }
        if more > 0.0 {
            *speed *= (1.0 + more) as f32;
        }
    }
    /// `native_item_damaged` (server): a crafted item's extra durability is a chance not to wear.
    pub fn item_damaged(
        game: &mut Game<'_>,
        player: u128,
        item: &str,
        cancel: &mut bool,
    ) {
        let Some(st) = worn(game, player)
            .into_iter()
            .map(|w| w.1)
            .find(|s| &*s.item == item) else { return };
        let Some(list) = crafted_fx(&st) else { return };
        let dur: f64 = list.iter().filter(|f| f.kind == Kind::Dur).map(|f| f.v).sum();
        if dur > 0.0 && rand01() < dur / (1.0 + dur) {
            *cancel = true;
        }
    }
    /// `native_food_level_changed` (server): the farmer's chance to keep hunger.
    pub fn food_changed(player: u128, from: i32, to: &mut i32, cancel: &mut bool) {
        if *to < from
            && snap_of(player).is_some_and(|s| s.hsave > 0.0 && rand01() < s.hsave)
        {
            *cancel = true;
        }
    }
    /// `native_place_block` (server): the builder's deed and chance to keep the block; what players place is remembered.
    pub fn placed(game: &mut Game<'_>, st: &ItemStack, pos: [i32; 3]) {
        with(&PLACED, |m| m.insert(pos, now()));
        let Some(p) = game.classic_acting_player() else { return };
        let Some(c) = cfg() else { return };
        push(Ev::Deed(p.uuid, P_BUILDER, c.deed("build_block")));
        if p.game_mode != 1
            && snap_of(p.uuid).is_some_and(|s| s.nocost > 0.0 && rand01() < s.nocost)
        {
            push(Ev::Give(p.uuid, stack(&st.item, 1)));
        }
    }
    /// `native_use_item_on` (server): bone meal the farmer may keep.
    pub fn use_item_on(game: &mut Game<'_>, st: &ItemStack) {
        if &*st.item != "minecraft:bone_meal" {
            return;
        }
        let Some(p) = game.classic_acting_player() else { return };
        if p.game_mode != 1
            && snap_of(p.uuid).is_some_and(|s| s.bmfree > 0.0 && rand01() < s.bmfree)
        {
            push(Ev::Give(p.uuid, stack("minecraft:bone_meal", 1)));
        }
    }
    /// `native_player_fish` (server): a reel-in with a fish on the hook: the item the game spawns next is the catch.
    pub fn player_fish(player: u128, state: i32) {
        if state == 2 {
            with(&FISHING, |m| m.insert(player, now()));
        }
    }
    /// `native_item_spawn` (server): a catch: the fisher's deed, a double, a treasure, its experience.
    pub fn item_spawn(game: &mut Game<'_>, item: &str, count: i32) {
        let Some(uuid) = game
            .lan_acting_uuid
            .or_else(|| game.classic_acting_player().map(|p| p.uuid)) else { return };
        let caught = with(
            &FISHING,
            |m| m.remove(&uuid).is_some_and(|t| now().saturating_sub(t) <= 1),
        );
        if !caught {
            return;
        }
        let Some(c) = cfg() else { return };
        let k = kind_of(item);
        let what = if matches!(k, "cod" | "salmon" | "pufferfish" | "tropical_fish") {
            "fish_fish"
        } else if matches!(
            k, "bow" | "enchanted_book" | "fishing_rod" | "name_tag" | "nautilus_shell" |
            "saddle"
        ) {
            "fish_treasure"
        } else {
            "fish_junk"
        };
        push(Ev::Deed(uuid, P_FISHER, c.deed(what)));
        let Some(sn) = snap_of(uuid) else { return };
        let mut more = rolls(&sn.dup_fish).round() as u32;
        if rand01() < sn.dfish {
            more += 1;
        }
        if more > 0 {
            push(Ev::Give(uuid, stack(item, count.max(1) as u32 * more)));
        }
        if sn.treasure > 0.0 && rand01() < sn.treasure {
            const T: [&str; 4] = [
                "minecraft:name_tag",
                "minecraft:saddle",
                "minecraft:nautilus_shell",
                "minecraft:lily_pad",
            ];
            push(Ev::Give(uuid, stack(T[((rand01() * 4.0) as usize).min(3)], 1)));
        }
        if has_syn(sn.syn, S_SEA) && rand01() < 0.1 {
            push(Ev::Give(uuid, stack("minecraft:pufferfish", 1)));
        }
        if sn.xp_fish > 0.0 {
            let xp = (3.5 * sn.xp_fish + rand01()).floor() as u32;
            if xp > 0 {
                push(Ev::Xp(uuid, xp));
            }
        }
    }
    const BOSSES: [&str; 4] = ["ender_dragon", "wither", "warden", "elder_guardian"];
    const STRONG: [&str; 14] = [
        "enderman",
        "blaze",
        "witch",
        "evoker",
        "vindicator",
        "ravager",
        "piglin_brute",
        "ghast",
        "wither_skeleton",
        "guardian",
        "shulker",
        "breeze",
        "hoglin",
        "illusioner",
    ];
    const HOSTILE: [&str; 21] = [
        "zombie",
        "zombie_villager",
        "husk",
        "drowned",
        "skeleton",
        "stray",
        "bogged",
        "spider",
        "cave_spider",
        "creeper",
        "slime",
        "magma_cube",
        "phantom",
        "pillager",
        "silverfish",
        "endermite",
        "vex",
        "zoglin",
        "piglin",
        "zombified_piglin",
        "creaking",
    ];
    const NO_DEED: [&str; 12] = [
        "villager",
        "wandering_trader",
        "iron_golem",
        "snow_golem",
        "allay",
        "cat",
        "wolf",
        "parrot",
        "horse",
        "donkey",
        "mule",
        "player",
    ];
    /// `native_mob_killed` (server): the hunter's deed and the experience from mobs.
    pub fn mob_killed(player: u128, kind: &str) {
        let k = kind_of(kind);
        let Some(c) = cfg() else { return };
        let (what, xp) = if BOSSES.contains(&k) {
            ("kill_boss", 50.0)
        } else if STRONG.contains(&k) {
            ("kill_strong", 10.0)
        } else if HOSTILE.contains(&k) {
            ("kill_hostile", 5.0)
        } else if NO_DEED.contains(&k) {
            return;
        } else {
            ("kill_animal", 2.0)
        };
        push(Ev::Deed(player, P_HUNTER, c.deed(what)));
        if let Some(sn) = snap_of(player) {
            let more = (xp * sn.xp_mobs + rand01()).floor();
            if more >= 1.0 {
                push(Ev::Xp(player, more as u32));
            }
        }
    }
    /// `native_block_exp` (server): an ore's experience, more for its breaker's skills.
    pub fn block_exp(pos: [i32; 3], experience: &mut u32) {
        let Some((uuid, at)) = with(&BROKEN, |m| m.get(&pos).copied()) else { return };
        if now().saturating_sub(at) > 2 || *experience == 0 {
            return;
        }
        let Some(sn) = snap_of(uuid) else { return };
        let share = sn.xp_ores + if has_syn(sn.syn, S_VEIN) { 0.5 } else { 0.0 };
        if share > 0.0 {
            *experience = (*experience as f64 * (1.0 + share) + rand01()).floor() as u32;
        }
    }
    /// `native_player_container_open` (server): who loads a furnace or a brewing stand.
    pub fn container_open(player: u128, menu: &str, pos: Option<[i32; 3]>) {
        let Some(pos) = pos else { return };
        if menu.contains("furnace") || menu.contains("smoker")
            || menu.contains("brewing")
        {
            with(
                &LOADERS,
                |m| {
                    if m.len() > 4096 {
                        m.clear();
                    }
                    m.insert(pos, player);
                },
            );
        }
    }
    pub fn furnace_smelt(pos: [i32; 3], result: &str) {
        push(Ev::Smelt(pos, result.to_owned()));
    }
    pub fn brewed(pos: [i32; 3]) {
        push(Ev::Brewed(pos));
    }
    const DISHES: [&str; 11] = [
        "bread",
        "cake",
        "cookie",
        "pumpkin_pie",
        "mushroom_stew",
        "beetroot_soup",
        "rabbit_stew",
        "suspicious_stew",
        "golden_carrot",
        "golden_apple",
        "glistering_melon_slice",
    ];
    /// `native_item_crafted` (server): the blacksmith's and the cook's deeds.
    pub fn item_crafted(player: u128, st: &ItemStack) {
        let Some(c) = cfg() else { return };
        let k = kind_of(&st.item);
        let n = st.count.max(1) as f64;
        if is_type(&st.item, "armor") {
            push(Ev::Deed(player, P_BLACKSMITH, c.deed("smith_armor") * n));
        } else if is_type(&st.item, "any") {
            push(Ev::Deed(player, P_BLACKSMITH, c.deed("smith_tool") * n));
        } else if DISHES.contains(&k) {
            push(Ev::Deed(player, P_COOK, c.deed("cook_craft") * n));
        }
    }
    /// Merges a crafter's bonuses for one item: the same kind of bonus adds up.
    fn merged(list: &[&Fx]) -> Vec<Fx> {
        let mut out: Vec<Fx> = Vec::new();
        for f in list {
            if let Some(o) = out
                .iter_mut()
                .find(|o| {
                    o.kind == f.kind && o.attr == f.attr && o.op == f.op && o.tc == f.tc
                        && o.x == f.x
                })
            {
                o.v += f.v;
            } else {
                out.push((*f).clone());
            }
        }
        out
    }
    /// A bonus with only a kind and a value (the synergies' crafted bonuses).
    fn simple_fx(kind: Kind, v: f64) -> Fx {
        Fx {
            kind,
            v,
            op: 0,
            attr: String::new(),
            dc: Dc::Any,
            cond: Cond::None,
            x: 0.0,
            e: "any".to_owned(),
            per_gem: None,
            per: Per::None,
            tc: Tc::None,
            inner: None,
        }
    }
    fn fx_json(f: &Fx) -> serde_json::Value {
        let kind = match f.kind {
            Kind::Attr => "attr",
            Kind::Dmg => "dmg",
            Kind::Crit => "crit",
            Kind::CritDmg => "critdmg",
            Kind::Evasion => "evasion",
            Kind::Blocking => "blocking",
            Kind::Heal => "heal",
            Kind::Stealth => "stealth",
            Kind::LootDup => "lootdup",
            Kind::DrawSpeed => "draw_speed",
            Kind::Arrow => "arrow",
            Kind::Ignite => "ignite",
            Kind::Dur => "dur",
            Kind::GSock => "gsock",
            Kind::QCap => "qcap",
            Kind::InHeal => "inheal",
            _ => "none",
        };
        let mut v = serde_json::json!(
            { "t" : kind, "v" : f.v, "op" : f.op, "x" : f.x, "e" : f.e }
        );
        if !f.attr.is_empty() {
            v["a"] = serde_json::Value::from(f.attr.clone());
        }
        match f.tc {
            Tc::Poison => v["tc"] = "poison".into(),
            Tc::Burn => v["tc"] = "burn".into(),
            Tc::None => {}
        }
        v
    }
    /// `native_prepare_item_craft` (server): what a crafter makes carries their bonus: equipment (attributes,
    /// durability, sockets), food (the cook's), planks (the carpenter's fifth).
    pub fn prepare_craft(player: u128, result: &mut Option<ItemStack>) {
        let Some(out) = result.as_mut() else { return };
        let Some(sn) = snap_of(player) else { return };
        if has_syn(sn.syn, S_CARPENTRY) && out.item.ends_with("_planks")
            && out.count == 4
        {
            out.count = 5;
        }
        if food(&out.item).is_some() {
            if let Some(tag) = food_tag(player, &sn) {
                set_our_tag(out, Some(tag));
            }
            return;
        }
        if gem_class(&out.item).is_none() && !is_type(&out.item, "any")
            && jewel_kind(&out.item).is_none()
        {
            return;
        }
        let fits: Vec<&Fx> = sn
            .craft
            .iter()
            .filter(|(ty, _)| ty == "any" || is_type(&out.item, ty))
            .map(|(_, f)| f)
            .collect();
        let mut list = merged(&fits);
        let equip = gem_class(&out.item).is_some() && jewel_kind(&out.item).is_none();
        if equip && has_syn(sn.syn, S_FORGE) {
            list.push(simple_fx(Kind::Dur, 0.10));
        }
        if equip && has_syn(sn.syn, S_GRAND) {
            list.push(simple_fx(Kind::GSock, 1.0));
        }
        if list.is_empty() {
            return;
        }
        let sockets: f64 = list
            .iter()
            .filter(|f| f.kind == Kind::GSock)
            .map(|f| f.v)
            .sum();
        let json = serde_json::Value::Array(
                list.iter().filter(|f| f.kind != Kind::GSock).map(fx_json).collect(),
            )
            .to_string();
        let k = |s: &str| JavaString::from(s);
        let tag = Compound::from([
            (k("by"), Tag::String(k(&format!("{player:032x}")))),
            (k("fx"), Tag::String(k(&json))),
        ]);
        set_our_tag(out, Some(tag));
        if sockets > 0.0 && gem_class(&out.item).is_some() {
            let (cap, list) = read_sockets(out);
            let cap = cap.unwrap_or(0).max(base_sockets(&out.item))
                + sockets.round() as u32;
            write_sockets(out, cap.min(MAX_SOCKETS + 1), &list);
        }
    }
    /// `native_prepare_item_enchant` (server): a lower level requirement.
    pub fn prepare_enchant(player: u128, costs: &mut [i32; 3]) {
        let Some(sn) = snap_of(player) else { return };
        if sn.ench_req == 0.0 {
            return;
        }
        for (i, c) in costs.iter_mut().enumerate() {
            if *c > 0 {
                *c = ((*c as f64 * (1.0 + sn.ench_req)).round() as i32)
                    .max(i as i32 + 1);
            }
        }
    }
    /// `native_enchant_item` (server): the enchanter's deed, and now and then the levels back.
    pub fn enchanted(player: u128, levels: i32) {
        let Some(c) = cfg() else { return };
        push(
            Ev::Deed(player, P_ENCHANTER, c.deed("enchant_level") * levels.max(1) as f64),
        );
        if snap_of(player).is_some_and(|s| s.ench_free > 0.0 && rand01() < s.ench_free) {
            push(Ev::Levels(player, levels.max(1)));
        }
    }
    /// `native_anvil_craft_post` (server): books joined (the enchanter), repairs and the rest (the blacksmith).
    pub fn anvil_taken(
        player: u128,
        left: Option<&ItemStack>,
        right: Option<&ItemStack>,
    ) {
        let Some(c) = cfg() else { return };
        if right.is_some_and(|r| gem_of(&r.item).is_some()) {
            return;
        }
        let book = |s: Option<&ItemStack>| {
            s.is_some_and(|s| &*s.item == "minecraft:enchanted_book")
        };
        if book(right) || (book(left) && book(right)) {
            push(Ev::Deed(player, P_ENCHANTER, c.deed("enchant_book")));
        } else if left.is_some() && right.is_some() {
            push(Ev::Deed(player, P_BLACKSMITH, c.deed("smith_anvil")));
        }
    }
    /// `native_entity_breed` (server): a farmer's offspring, now and then twins.
    pub fn bred(game: &mut Game<'_>, parent: u32) {
        let Some(r) = game.entity(parent) else { return };
        let (Some(kind), Some(at)) = (
            game.entity_kind(r),
            game.entity_position(r),
        ) else { return };
        push(Ev::Breed(kind.id(game), at));
    }
    /// `native_living_entity_use_item_finish` (server): a player ate or drank.
    pub fn used(stack: &ItemStack, entity: Option<i32>) {
        let Some(uuid) = entity.and_then(uuid_of_entity) else { return };
        if &*stack.item == "minecraft:potion" || food(&stack.item).is_some() {
            push(Ev::Consumed(uuid, stack.clone()));
        }
    }
    /// `native_mob_killed`'s twin for blocks: the loot of a block or a mob a player broke or killed.
    /// Deeds (ores, stone, logs, crops), more loot from the skills and the synergies, gems.
    pub fn loot_drops(items:&horizon_client::items::Items,context: &NativeLootDrops<'_>, drops: &mut Vec<ItemStack>) {
        let Some(uuid) = context.player else { return };
        let Some(c) = cfg() else { return };
        let sn = snap_of(uuid).unwrap_or_default();
        if let Some((mob, _)) = context.entity.filter(|_| context.block.is_none()) {
            let _ = mob;
            mob_loot(context, drops, &sn);
            return;
        }
        let Some((pos, _)) = context.block else { return };
        let Some(block) = context.table.strip_prefix("minecraft:blocks/") else {
            return
        };
        with(&BROKEN, |m| m.insert(pos, (uuid, now())));
        if with(&PLACED, |m| m.remove(&pos)).is_some() {
            return;
        }
        use crate::game::api_values::TryIntoEngine;let silk = context.tool.and_then(|t|t.try_into_engine(items).ok())
            .is_some_and(|t| t.enchantment_level("minecraft:silk_touch") > 0);
        let ore = block
            .trim_start_matches("deepslate_")
            .trim_start_matches("nether_")
            .strip_suffix("_ore");
        if let Some(ore) = ore {
            if !silk {
                push(Ev::Deed(uuid, P_MINER, c.deed(&format!("ore_{ore}"))));
                if has_syn(sn.syn, S_SMELT) && rand01() < 0.12 {
                    for d in drops.iter_mut() {
                        let ingot = match kind_of(&d.item) {
                            "raw_iron" => "minecraft:iron_ingot",
                            "raw_gold" => "minecraft:gold_ingot",
                            "raw_copper" => "minecraft:copper_ingot",
                            _ => continue,
                        };
                        d.item = ingot.into();
                    }
                }
                if ore == "lapis" && has_syn(sn.syn, S_VEIN) {
                    drops
                        .push(
                            stack("minecraft:lapis_lazuli", 1 + (rand01() < 0.5) as u32),
                        );
                }
                gem_drops(&c, ore, uuid, &sn, drops);
            }
            return;
        }
        if block == "ancient_debris" {
            push(Ev::Deed(uuid, P_MINER, c.deed("ancient_debris")));
            return;
        }
        if matches!(
            block, "stone" | "deepslate" | "andesite" | "diorite" | "granite" | "tuff" |
            "netherrack" | "basalt" | "blackstone" | "calcite" | "end_stone"
        ) {
            push(Ev::Deed(uuid, P_MINER, c.deed("stone")));
            return;
        }
        let log = (block.ends_with("_log") || block.ends_with("_stem"))
            && !block.starts_with("stripped_");
        if log {
            push(Ev::Deed(uuid, P_LUMBERJACK, c.deed("wood_log")));
            let mut more = rolls(&sn.log_yield);
            if has_syn(sn.syn, S_CARPENTRY) && rand01() < 0.15 {
                more += 1.0;
            }
            if more >= 1.0 {
                if let Some(d) = drops.iter_mut().find(|d| d.item.ends_with(block)) {
                    d.count += more as u32;
                }
            }
            if sn.fell && sn.sneaking {
                push(
                    Ev::Fell(uuid, context.dimension.to_owned(), pos, block.to_owned()),
                );
            }
            return;
        }
        if let Some(wood) = block.strip_suffix("_leaves") {
            if sn.sapling > 0.0 && rand01() < sn.sapling {
                let sapling = match wood {
                    "mangrove" => "mangrove_propagule".to_owned(),
                    "azalea" => "azalea".to_owned(),
                    "flowering_azalea" => "flowering_azalea".to_owned(),
                    w => format!("{w}_sapling"),
                };
                drops.push(stack(&format!("minecraft:{sapling}"), 1));
            }
            return;
        }
        let (produce, seed, replant, ripe) = match block {
            "wheat" => {
                (
                    "wheat",
                    "wheat_seeds",
                    "wheat",
                    drops.iter().any(|d| kind_of(&d.item) == "wheat"),
                )
            }
            "beetroots" => {
                (
                    "beetroot",
                    "beetroot_seeds",
                    "beetroots",
                    drops.iter().any(|d| kind_of(&d.item) == "beetroot"),
                )
            }
            "carrots" => {
                (
                    "carrot",
                    "carrot",
                    "carrots",
                    drops
                        .iter()
                        .filter(|d| kind_of(&d.item) == "carrot")
                        .map(|d| d.count)
                        .sum::<u32>() >= 2,
                )
            }
            "potatoes" => {
                (
                    "potato",
                    "potato",
                    "potatoes",
                    drops
                        .iter()
                        .filter(|d| kind_of(&d.item) == "potato")
                        .map(|d| d.count)
                        .sum::<u32>() >= 2,
                )
            }
            "nether_wart" => {
                (
                    "nether_wart",
                    "nether_wart",
                    "nether_wart",
                    drops
                        .iter()
                        .filter(|d| kind_of(&d.item) == "nether_wart")
                        .map(|d| d.count)
                        .sum::<u32>() >= 2,
                )
            }
            "cocoa" => {
                (
                    "cocoa_beans",
                    "",
                    "",
                    drops
                        .iter()
                        .filter(|d| kind_of(&d.item) == "cocoa_beans")
                        .map(|d| d.count)
                        .sum::<u32>() >= 2,
                )
            }
            "melon" => ("melon_slice", "", "", true),
            "pumpkin" => ("pumpkin", "", "", true),
            _ => return,
        };
        if !ripe {
            return;
        }
        let deed = if matches!(block, "melon" | "pumpkin") {
            c.deed("farm_melon")
        } else {
            c.deed("farm_crop")
        };
        push(Ev::Deed(uuid, P_FARMER, deed));
        let mut more = rolls(&sn.crop_yield);
        if has_syn(sn.syn, S_GARDEN) && rand01() < 0.15 {
            more += 1.0;
        }
        if more >= 1.0 {
            drops.push(stack(&format!("minecraft:{produce}"), more as u32));
        }
        if sn.replant && !replant.is_empty() {
            if let Some(i) = drops.iter().position(|d| kind_of(&d.item) == seed) {
                if drops[i].count > 1 {
                    drops[i].count -= 1;
                } else {
                    drops.remove(i);
                }
                push(
                    Ev::Command(
                        format!(
                            "execute in {} run setblock {} {} {} minecraft:{replant}",
                            context.dimension, pos[0], pos[1], pos[2]
                        ),
                    ),
                );
            }
        }
    }
    /// A mob's loot: more of it (the hunter's skills), cooked meat and potion ingredients (synergies).
    fn mob_loot(context: &NativeLootDrops<'_>, drops: &mut Vec<ItemStack>, sn: &Snap) {
        let kind = context.entity.map(|e| kind_of(e.1).to_owned()).unwrap_or_default();
        let mut extra = Vec::new();
        for d in drops.iter() {
            if is_type(&d.item, "any") {
                continue;
            }
            let more = rolls(&sn.dup_mobs);
            if more >= 1.0 || (more > 0.0 && rand01() < more) {
                extra.push(stack(&d.item, d.count * more.max(1.0) as u32));
            }
        }
        drops.extend(extra);
        if has_syn(sn.syn, S_FEAST) {
            let mut one_more = false;
            for d in drops.iter_mut() {
                let cooked = match kind_of(&d.item) {
                    "beef" => "minecraft:cooked_beef",
                    "porkchop" => "minecraft:cooked_porkchop",
                    "chicken" => "minecraft:cooked_chicken",
                    "mutton" => "minecraft:cooked_mutton",
                    "rabbit" => "minecraft:cooked_rabbit",
                    "cod" => "minecraft:cooked_cod",
                    "salmon" => "minecraft:cooked_salmon",
                    _ => continue,
                };
                d.item = cooked.into();
                if !one_more && rand01() < 0.3 {
                    d.count += 1;
                    one_more = true;
                }
            }
        }
        if has_syn(sn.syn, S_GATHER) && rand01() < 0.08 {
            let ingredient = match kind.as_str() {
                "spider" | "cave_spider" => "spider_eye",
                "blaze" => "blaze_powder",
                "ghast" => "ghast_tear",
                "rabbit" => "rabbit_foot",
                "phantom" => "phantom_membrane",
                "creeper" => "gunpowder",
                "witch" => "glowstone_dust",
                "magma_cube" => "magma_cream",
                "slime" => "slime_ball",
                "drowned" | "guardian" => "prismarine_crystals",
                "zombie" | "husk" => "fermented_spider_eye",
                _ => "",
            };
            if !ingredient.is_empty() {
                drops.push(stack(&format!("minecraft:{ingredient}"), 1));
            }
        }
    }
    /// A HEAD hook's guard against the server's own lock: hooks never take it (see `server_tick`).
    /// Each player's learned skills: the hooks' copy on the server, else the window's.
    pub(super) fn learned_of(uuid: u128) -> Vec<u16> {
        if let Some(l) = lock(&LEARNED).as_ref().and_then(|m| m.get(&uuid)) {
            return l.clone();
        }
        lock(&CLIENT)
            .as_ref()
            .map(|c| {
                c
                    .learned
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| **l)
                    .map(|(i, _)| i as u16)
                    .collect()
            })
            .unwrap_or_default()
    }
    static CLIENT_RU: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(
        false,
    );
    pub(super) fn tr(r: &'static str, e: &'static str) -> &'static str {
        if CLIENT_RU.load(Ordering::Relaxed) { r } else { e }
    }
    pub(super) fn lang() -> usize {
        if CLIENT_RU.load(Ordering::Relaxed) { 0 } else { 1 }
    }
    fn prof_name(p: usize) -> &'static str {
        if CLIENT_RU.load(Ordering::Relaxed) { PROF_RU[p] } else { PROF_EN[p] }
    }
    struct Client {
        mastery:Mastery,
        order:Vec<u16>,
        route:Route,
        prof:usize,
        confirm:Option<u8>,
        learned: Vec<bool>,
        general: i32,
        bought: u32,
        max: u32,
        cost: u32,
        xp: u32,
        xp_buy: bool,
        prof_max: u32,
        earned: [u32; NP],
        cur: [f32; NP],
        need: [f32; NP],
        bond: u32,
        /// Tree, synergies, jewelry, mastery.
        tab: u8,
        /// The tab the next opening shows (J: the jewelry).
        want_tab: Option<u8>,
        /// What the server says this player wears (rings, necklace, quiver) and how many ring slots are open.
        worn: Vec<Option<ItemStack>>,
        ring_slots: usize,
        cam: [f32; 2],
        zoom: f32,
        /// A press: where the mouse and the camera were, and whether it moved since.
        drag: Option<([f32; 2], [f32; 2], bool)>,
        centered: bool,
        note: Option<(String, Instant)>,
        /// "+1 point" over the hotbar.
        toast: Option<(String, Instant)>,
        out: Vec<(&'static str, Vec<u8>)>,
        close: bool,
        refresh_at: Option<Instant>,
        born: Instant,
        /// When the icons were last put in the shared mod image (another mod, a minimap,
        /// may draw over it while the tree is open: they are put back every second).
        atlas_at: Instant,
    }
    static CLIENT: Mutex<Option<Client>> = Mutex::new(None);
    static ATLAS: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    fn atlas() -> Option<&'static Vec<u8>> {
        ATLAS
            .get_or_init(|| {
                let bytes: &[u8] = ATLAS_DATA;
                let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
                    .read_info()
                    .ok()?;
                let mut buf = vec![0u8; 1024 * 1024 * 4];
                let info = reader.next_frame(&mut buf).ok()?;
                (info.width == 1024 && info.height == 1024
                    && info.color_type == png::ColorType::Rgba
                    && info.bit_depth == png::BitDepth::Eight)
                    .then_some(buf)
            })
            .as_ref()
    }
    fn mine(game: &Game<'_>, screen: &NativeScreenView<'_>) -> bool {
        screen.id == "mod" && game.mod_screen() == Some(MOD)
    }
    impl Client {
        fn new() -> Self {
            Client {
                mastery:Mastery::default(),
                order:Vec::new(),
                route:Route::default(),
                prof:P_HUNTER,
                confirm:None,
                learned: vec![false; tree().skills.len()],
                general: 0,
                bought: 0,
                max: 0,
                cost: 0,
                xp: 0,
                xp_buy: false,
                prof_max: 40,
                earned: [0; NP],
                cur: [0.0; NP],
                need: [0.0; NP],
                bond: 0,
                tab: 0,
                want_tab: None,
                worn: vec![None; JW_SLOTS],
                ring_slots: 2,
                cam: [0.0, 0.0],
                zoom: 1.5,
                drag: None,
                centered: false,
                note: None,
                toast: None,
                out: Vec::new(),
                close: false,
                refresh_at: None,
                born: Instant::now(),
                atlas_at: Instant::now(),
            }
        }
        fn at(&self, w: f32, h: f32, p: [f32; 2]) -> [f32; 2] {
            [
                w / 2.0 + (p[0] - self.cam[0]) * self.zoom,
                h / 2.0 + (p[1] - self.cam[1]) * self.zoom,
            ]
        }
        fn hovered(&self, w: f32, h: f32, m: [f32; 2]) -> Option<usize> {
            if m[1] >= h - BAR || m[1] < TABS_H {
                return None;
            }
            tree()
                .skills
                .iter()
                .position(|s| {
                    let c = self.at(w, h, [s.x, s.y]);
                    let r = s.size * self.zoom / 2.0;
                    (m[0] - c[0]).abs() <= r && (m[1] - c[1]).abs() <= r
                })
        }
        fn learned_list(&self) -> Vec<u16> {
            self.order.clone()
        }
        /// Points left by profession and general, as the server works them out.
        fn left(&self, counts: &[u32; NP]) -> ([u32; NP], u32) {
            points_left(&self.earned, &self.mastery.spent(counts), self.bought)
        }
        fn can_learn(&self, i: usize, counts: &[u32; NP]) -> bool {
            let (free, general) = self.left(counts);
            can_pay(&free, general, tree().skills[i].prof)
                && reachable(tree(), &self.learned, i)
        }
    }
    const BAR: f32 = 30.0;
    const TABS_H: f32 = 18.0;
    const SPRITE: &str = horizon_client::hud::MOD_IMAGE_SPRITE;
    fn buy_rect(w: f32, h: f32) -> [f32; 4] {
        [w - 156.0, h - BAR + 6.0, 150.0, BAR - 12.0]
    }
    fn tab_rect(i: usize,w:f32) -> [f32; 4] {
        let span=((w-4.)/4.).min(92.);
        [4.0 + i as f32 * span, 2.0, span-4., TABS_H - 4.0]
    }
    /// The bottom bar's profession chips: where chip `k` (in the ring's order) is; they share the width left.
    fn chip_rect(k: usize, w: f32, h: f32, buy: bool) -> [f32; 4] {
        let x0 = 64.0;
        let room = w - x0 - if buy { 158.0 } else { 4.0 };
        let cw = (room / NP as f32).clamp(24.0, 44.0);
        [x0 + k as f32 * cw, h - BAR + 3.0, cw - 2.0, BAR - 6.0]
    }
    fn inside(p: [f32; 2], r: [f32; 4]) -> bool {
        p[0] >= r[0] && p[0] < r[0] + r[2] && p[1] >= r[1] && p[1] < r[1] + r[3]
    }
    fn line(
        game: &Game<'_>,
        b: &mut HudBatch,
        p0: [f32; 2],
        p1: [f32; 2],
        width: f32,
        argb: u32,
    ) {
        let (dx, dy) = (p1[0] - p0[0], p1[1] - p0[1]);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 0.01 {
            return;
        }
        let (nx, ny) = (-dy / len * width / 2.0, dx / len * width / 2.0);
        game.native_quad(
            b,
            [
                [p0[0] + nx, p0[1] + ny],
                [p1[0] + nx, p1[1] + ny],
                [p1[0] - nx, p1[1] - ny],
                [p0[0] - nx, p0[1] - ny],
            ],
            argb,
        );
    }
    fn wrap(game: &Game<'_>, s: &str, w: f32) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = String::new();
        for word in s.split(' ') {
            let next = if cur.is_empty() {
                word.to_owned()
            } else {
                format!("{cur} {word}")
            };
            if !cur.is_empty() && game.classic_width(&next) > w {
                out.push(std::mem::replace(&mut cur, word.to_owned()));
            } else {
                cur = next;
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
        out
    }
    /// A box of lines by the mouse.
    fn panel(game: &Game<'_>, b: &mut HudBatch, rows: &[(String, u32)], m: [f32; 2]) {
        let width = rows
            .iter()
            .map(|(l, _)| game.classic_width(l))
            .fold(0.0f32, f32::max) + 8.0;
        let height = rows.len() as f32 * 10.0 + 7.0;
        let x = if m[0] + 12.0 + width > b.width {
            (m[0] - 12.0 - width).max(0.0)
        } else {
            m[0] + 12.0
        };
        let y = (m[1] - 4.0).min(b.height - height - 2.0).max(0.0);
        game.native_fill(b, [x - 1.0, y - 1.0, width + 2.0, height + 2.0], 0xFF3A2A5A);
        game.native_fill(b, [x, y, width, height], 0xF0100818);
        for (n, (l, colour)) in rows.iter().enumerate() {
            game.classic_text(b, l, [x + 4.0, y + 4.0 + n as f32 * 10.0], *colour, true);
        }
    }
    fn tooltip(game: &Game<'_>, b: &mut HudBatch, c: &Client, i: usize, m: [f32; 2]) {
        let t = tree();
        let s = &t.skills[i];
        let lang = lang();
        let title = [0xFFFFFF, 0xFFD86A, 0x8AD8FF, 0xC08AFF, 0xFFA05A][s.frame.min(4)];
        let mut rows: Vec<(String, u32)> = vec![(s.name[lang].clone(), title)];
        if let (Some(p), false) = (s.prof, s.start) {
            rows.push((prof_name(p).to_owned(), 0x8A8A9A));
        }
        let mut grey = false;
        for (text, flag) in &s.lines[lang] {
            let colour = match flag {
                1 => 0x9CB4FF,
                2 => 0xB0B0B0,
                _ => {
                    grey = true;
                    0x7A7A7A
                }
            };
            rows.extend(wrap(game, text, 230.0).into_iter().map(|l| (l, colour)));
        }
        if grey {
            rows.push((
                tr(
                        "Серые бонусы пока не работают в Horizon",
                        "Grey bonuses don't work in Horizon yet",
                    )
                    .to_owned(),
                0x5A5A5A,
            ));
        }
        let list = c.learned_list();
        let counts = prof_counts(&list);
        let main = main_set(&list);
        let n_main = main.iter().filter(|m| **m).count();
        if let Some(p) = s.prof {
            if !main[p] && (n_main >= MAIN_BRANCHES || !s.start) {
                let pct = (side_share() * 100.0).round();
                let line = if CLIENT_RU.load(Ordering::Relaxed) {
                    format!("Побочная профессия: бонусы ×{pct}%")
                } else {
                    format!("Side profession: bonuses ×{pct}%")
                };
                rows.push((line, 0xC08A5A));
            } else if !main[p] && s.start && !c.learned[i] {
                rows.push((
                    tr(
                            "Станет основной профессией",
                            "Becomes a main profession",
                        )
                        .to_owned(),
                    0x8AD8FF,
                ));
            }
        }
        let (free, general) = c.left(&counts);
        if c.learned[i] {
            rows.push((tr("Изучено", "Learned").to_owned(), 0x55FF55));
        } else if !reachable(t, &c.learned, i) {
            let why = if c.learned.iter().any(|&l| l) {
                tr(
                    "Нет связи с изученными умениями",
                    "Not connected to a learned skill",
                )
            } else {
                tr(
                    "Начните с умения класса",
                    "Start with a class skill",
                )
            };
            rows.push((why.to_owned(), 0xFF5555));
        } else if !can_pay(&free, general, s.prof) {
            rows.push((
                tr(
                        "Нет очков: работайте по профессии",
                        "No points: work at the profession",
                    )
                    .to_owned(),
                0xFFAA00,
            ));
        } else if s.prof.is_some_and(|p| free[p] == 0) && general == 0 {
            rows.push((
                tr(
                        "ЛКМ — изучить за 2 очка других профессий",
                        "Click to learn for 2 points of other professions",
                    )
                    .to_owned(),
                0xFFD86A,
            ));
        } else {
            rows.push((
                tr("ЛКМ — изучить", "Click to learn").to_owned(),
                0x55FF55,
            ));
        }
        if !c.learned[i] {
            let text=if c.mastery.goal==Some(i as u16) {tr("ПКМ — снять цель","Right-click to unpin")}
                else {tr("ПКМ — показать путь","Right-click to show path")};
            rows.push((text.to_owned(),AQUA));
        }
        panel(game, b, &rows, m);
    }
    /// The synergy tab: the professions on a circle, a bridge between the two of each synergy.
    fn syn_layout(w: f32, h: f32) -> Vec<[f32; 2]> {
        let t = tree();
        let n = t.ring.len().max(1);
        let avail = h - BAR - TABS_H - 14.0;
        let (rx, ry) = ((w / 2.0 - 46.0).max(40.0), (avail / 2.0 - 20.0).max(30.0));
        let cy = TABS_H + avail / 2.0;
        (0..n)
            .map(|k| {
                let a = -std::f32::consts::FRAC_PI_2
                    + k as f32 / n as f32 * std::f32::consts::TAU;
                [w / 2.0 + rx * a.cos(), cy + ry * a.sin()]
            })
            .collect()
    }
    fn ring_pos(p: usize) -> Option<usize> {
        tree().ring.iter().position(|r| r.0 == p)
    }
    /// A synergy's professions on the circle, where its bridge sits and the lines to draw: a pair's one line
    /// through the bridge, a triple's three spokes to its bridge, pulled toward the middle of the circle.
    fn syn_geom(
        y: &Syn,
        at: &[[f32; 2]],
        w: f32,
        h: f32,
    ) -> Option<([f32; 2], Vec<([f32; 2], [f32; 2])>)> {
        let mut pts = vec![at[ring_pos(y.a) ?], at[ring_pos(y.b) ?]];
        if let Some(c) = y.c {
            pts.push(at[ring_pos(c)?]);
        }
        let n = pts.len() as f32;
        let mut mid = [
            pts.iter().map(|p| p[0]).sum::<f32>() / n,
            pts.iter().map(|p| p[1]).sum::<f32>() / n,
        ];
        if y.c.is_none() {
            return Some((mid, vec![(pts[0], pts[1])]));
        }
        let centre = [w / 2.0, TABS_H + (h - BAR - TABS_H - 14.0) / 2.0];
        mid = [
            mid[0] + (centre[0] - mid[0]) * 0.45,
            mid[1] + (centre[1] - mid[1]) * 0.45,
        ];
        Some((mid, pts.into_iter().map(|p| (p, mid)).collect()))
    }
    /// The synergy under the mouse: by its bridge, else by its line.
    fn syn_hovered(w: f32, h: f32, m: [f32; 2]) -> Option<usize> {
        let t = tree();
        let at = syn_layout(w, h);
        if let Some(i) = t
            .syn
            .iter()
            .position(|y| {
                syn_geom(y, &at, w, h)
                    .is_some_and(|(c, _)| {
                        (m[0] - c[0]).abs() < 12.0 && (m[1] - c[1]).abs() < 12.0
                    })
            })
        {
            return Some(i);
        }
        let near = |a: [f32; 2], b: [f32; 2]| {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let len2 = dx * dx + dy * dy;
            if len2 < 1.0 {
                return false;
            }
            let k = (((m[0] - a[0]) * dx + (m[1] - a[1]) * dy) / len2).clamp(0.1, 0.9);
            let (px, py) = (a[0] + dx * k, a[1] + dy * k);
            ((m[0] - px).powi(2) + (m[1] - py).powi(2)).sqrt() < 5.0
        };
        t.syn
            .iter()
            .position(|y| {
                syn_geom(y, &at, w, h)
                    .is_some_and(|(_, lines)| lines.iter().any(|&(a, b)| near(a, b)))
            })
    }
    fn icon_src(i: u32) -> [f32; 4] {
        [(i % 64) as f32 * 16.0, (i / 64) as f32 * 16.0, 16.0, 16.0]
    }
    fn render_synergies(game: &Game<'_>, b: &mut HudBatch, c: &Client, m: [f32; 2]) {
        let t = tree();
        let (w, h) = (b.width, b.height);
        let at = syn_layout(w, h);
        let counts = prof_counts(&c.learned_list());
        let lit = syn_mask(&c.learned_list());
        let hover = syn_hovered(w, h, m);
        let order: Vec<usize> = (0..t.syn.len())
            .filter(|&i| Some(i) != hover)
            .chain(hover)
            .collect();
        for i in order {
            let y = &t.syn[i];
            let Some((mid, lines)) = syn_geom(y, &at, w, h) else { continue };
            let on = has_syn(lit, i);
            let hot = hover == Some(i);
            let colour = match (hot, on) {
                (true, _) => 0xFFFFD24A,
                (_, true) => 0xFFE8B84A,
                _ => 0xFF4A4458,
            };
            for (a, bb) in lines {
                line(game, b, a, bb, if hot { 5.0 } else { 3.0 }, colour);
            }
            let triple = y.c.is_some();
            if let Some(&[fx, fy, fw, fh]) = t.frames.get(if triple { 4 } else { 1 }) {
                let size = if triple { 30.0 } else { 20.0 }
                    + if hot { 6.0 } else { 0.0 };
                let dst = [mid[0] - size / 2.0, mid[1] - size / 2.0, size, size];
                let _ = game.classic_sprite(b, SPRITE, [fx, fy, fw, fh], dst);
                let _ = game
                    .classic_sprite(
                        b,
                        SPRITE,
                        icon_src(t.bridge_icon),
                        [
                            mid[0] - size / 4.0,
                            mid[1] - size / 4.0,
                            size / 2.0,
                            size / 2.0,
                        ],
                    );
                if on {
                    let _ = game
                        .classic_sprite(b, SPRITE, [fx + fw * 2.0, fy, fw, fh], dst);
                }
            }
        }
        for (k, &(p, icon)) in t.ring.iter().enumerate() {
            let pt = at[k];
            if let Some(&[fx, fy, fw, fh]) = t.frames.get(2) {
                let size = 28.0;
                let dst = [pt[0] - size / 2.0, pt[1] - size / 2.0, size, size];
                let _ = game.classic_sprite(b, SPRITE, [fx, fy, fw, fh], dst);
                let _ = game
                    .classic_sprite(
                        b,
                        SPRITE,
                        icon_src(icon),
                        [pt[0] - 7.0, pt[1] - 7.0, 14.0, 14.0],
                    );
                if counts[p] > 0 {
                    let _ = game
                        .classic_sprite(b, SPRITE, [fx + fw * 2.0, fy, fw, fh], dst);
                }
            }
            let name = prof_name(p);
            let tw = game.classic_width(name);
            game.classic_text(b, name, [pt[0] - tw / 2.0, pt[1] + 14.0], 0xD0C8E0, true);
        }
        if let Some(i) = hover {
            let y = &t.syn[i];
            let l = lang();
            let mut rows = vec![(y.name[l].clone(), 0xFFD86A)];
            for s in &y.lines[l] {
                rows.extend(wrap(game, s, 230.0).into_iter().map(|x| (x, 0x9CB4FF)));
            }
            for p in [Some(y.a), Some(y.b), y.c].into_iter().flatten() {
                let ok = counts[p] >= y.need;
                rows.push((
                    format!("{}: {}/{}", prof_name(p), counts[p].min(y.need), y.need),
                    if ok { 0x55FF55 } else { 0xFF8A5A },
                ));
            }
            let status = if has_syn(lit, i) {
                tr("Горит", "Lit")
            } else if y.c.is_some() {
                tr(
                    "Нужно взять узлы во всех трёх ветках",
                    "Learn skills in all three branches",
                )
            } else {
                tr(
                    "Нужно взять узлы в обеих ветках",
                    "Learn skills in both branches",
                )
            };
            rows.push((
                status.to_owned(),
                if has_syn(lit, i) { 0x55FF55 } else { 0x8A8A9A },
            ));
            panel(game, b, &rows, m);
        } else {
            let hint = tr(
                "Мостик загорается, когда в обеих профессиях взято нужное число узлов. Наведите на мостик.",
                "A bridge lights up once both professions have enough skills. Hover a bridge.",
            );
            let tw = game.classic_width(hint);
            game.classic_text(b, hint, [(w - tw) / 2.0, h - BAR - 14.0], 0x8A8A9A, true);
        }
    }
    const GOLD:u32=0xFFCE69;
    const AQUA:u32=0x65F4E0;
    const PALE:u32=0xDAD7F3;

    fn fit(game:&Game<'_>,text:&str,width:f32)->String{
        if game.classic_width(text)<=width {return text.to_owned()}
        let mut s=String::new();
        for ch in text.chars() {
            if game.classic_width(&format!("{s}{ch}..."))>width {break}
            s.push(ch);
        }
        s+"..."
    }
    fn label(g:&Game<'_>,b:&mut HudBatch,s:&str,x:f32,y:f32,width:f32,color:u32) {
        g.classic_text(b,&fit(g,s,width),[x,y],color,true);
    }
    fn border(g:&Game<'_>,b:&mut HudBatch,[x,y,w,h]:[f32;4],color:u32) {
        for r in [[x,y,w,1.],[x,y+h-1.,w,1.],[x,y,1.,h],[x+w-1.,y,1.,h]] {
            g.native_fill(b,r,0xFF000000|color);
        }
    }
    fn button(g:&Game<'_>,b:&mut HudBatch,r:[f32;4],m:[f32;2],text:&str,enabled:bool,accent:u32) {
        let hot=enabled && inside(m,r);
        g.native_fill(b,r,if hot {0xFF443463} else if enabled {0xFF2C2348} else {0xFF201C32});
        border(g,b,r,if hot {accent} else {0x483D61});
        let s=fit(g,text,r[2]-6.);
        g.classic_text(b,&s,[r[0]+(r[2]-g.classic_width(&s))/2.,r[1]+(r[3]-8.)/2.],
            if enabled{accent}else{0x968DAE},true);
    }
    impl Client {
        fn point_hint(&self,i:usize)->&'static str {
            let (free,general)=self.left(&prof_counts(&self.order));
            if tree().skills[i].prof.is_some_and(|p|free[p]>0) {tr("1 очко профессии","1 profession point")}
            else if general>0 {tr("1 общее очко","1 general point")}
            else if free.iter().sum::<u32>()>=2 {tr("Обмен за 2 очка","Trade 2 points")}
            else {tr("Нужно очко","Earn a point")}
        }
        fn focus(&mut self,i:usize){
            let s=&tree().skills[i];
            self.cam=[s.x,s.y];
            self.zoom=self.zoom.max(1.25);
        }
    }
    fn route_rect(w:f32)->[f32;4] { [5.,22.,(w-10.).min(248.),60.] }
    fn route_buttons(w:f32)->[[f32;4];3] {
        let [x,y,width,_]=route_rect(w);
        [[x+5.,y+39.,78.,16.],[x+87.,y+39.,78.,16.],[x+width-22.,y+4.,17.,15.]]
    }
    fn draw_route(g:&Game<'_>,b:&mut HudBatch,c:&Client,m:[f32;2]) {
        let (Some(&first),Some(&end))=(c.route.steps.first(),c.route.steps.last()) else{return};
        let t=tree();
        let r=route_rect(b.width);
        let [x,y,w,_]=r;
        g.native_fill(b,r,0xF5100D20);
        border(g,b,r,0x337F80);
        let heading=format!("{}  /  {}",tr("ЦЕЛЬ","GOAL"), t.skills[end].name[lang()]);
        label(g,b,&heading,x+6.,y+6.,w-32.,AQUA);
        let step=format!("{}  /  {}",prof_name(t.skills[first].prof.unwrap_or(0)),t.skills[first].name[lang()]);
        label(g,b,&step,x+6.,y+18.,w-12.,GOLD);
        let cost=format!("{} {}   ·   {}",tr("Осталось шагов","Steps left"),c.route.steps.len(),c.point_hint(first));
        label(g,b,&cost,x+6.,y+29.,w-12.,PALE);
        let [next,goal,clear]=route_buttons(b.width);
        button(g,b,next,m,tr("К шагу","Next step"),true,GOLD);
        button(g,b,goal,m,tr("К цели","Goal"),true,AQUA);
        button(g,b,clear,m,"x",true,PALE);
    }
    fn route_click(c:&mut Client,w:f32,m:[f32;2]) -> bool {
        if c.route.steps.is_empty() || !inside(m,route_rect(w)) {return false}
        let [next,goal,clear]=route_buttons(w);
        if inside(m,next) {c.focus(c.route.steps[0]);}
        if inside(m,goal) {c.focus(*c.route.steps.last().unwrap());}
        if inside(m,clear) {c.out.push((CH_ASK,vec![2,255,255]));}
        true
    }
    fn route_lines(g:&Game<'_>,b:&mut HudBatch,c:&Client) {
        let (w,h)=(b.width,b.height);
        let mut prev=c.route.anchor;
        for &i in &c.route.steps {
            let at=|j:usize| {let s=&tree().skills[j]; c.at(w,h,[s.x,s.y])};
            if let Some(j)=prev {
                line(g,b,at(j),at(i),6.,0xEF112434);
                line(g,b,at(j),at(i),3.,0xFF65F4E0);
            }
            prev=Some(i);
        }
    }
    fn route_nodes(g:&Game<'_>,b:&mut HudBatch,c:&Client) {
        for (k,&i) in c.route.steps.iter().enumerate() {
            let s=&tree().skills[i];
            let [x,y]=c.at(b.width,b.height,[s.x,s.y]);
            let r=s.size*c.zoom*0.5+2.;
            let color=if k==0 {GOLD} else {AQUA};
            border(g,b,[x-r,y-r,r*2.,r*2.],color);
            if k==0 || k+1==c.route.steps.len() {
                let text=if k+1==c.route.steps.len(){tr("Цель","Goal")}else{tr("Шаг 1","Next")};
                let tw=g.classic_width(text);
                g.native_fill(b,[x-tw/2.-3.,y-r-12.,tw+6.,12.],0xFF151023);
                g.classic_text(b,text,[x-tw/2.,y-r-10.],color,true);
            }
        }
    }

    struct Layout { x:f32,y:f32,w:f32,h:f32,left:f32 }
    impl Layout {
        fn new(w:f32,h:f32)->Self {
            let width=(w-8.).min(470.);
            let height=(h-TABS_H-BAR-8.).min(248.);
            Self{x:(w-width)/2.,y:TABS_H+(h-TABS_H-BAR-height)/2.,w:width,h:height,left:(width*0.31).clamp(99.,138.)}
        }
        fn row(&self,p:usize)->[f32;4]{
            let dy=(self.h-8.)/NP as f32;
            [self.x+4.,self.y+4.+dy*p as f32,self.left-7.,dy-1.]
        }
        fn card(&self,k:usize)->[f32;4]{
            let dy=(self.h-42.)/2.;
            [self.x+self.left+3.,self.y+37.+dy*k as f32,self.w-self.left-9.,dy-4.]
        }
        fn action(&self,k:usize)->[f32;4]{
            let [x,y,w,h]=self.card(k);
            [x+6.,y+h-22.,w-12.,17.]
        }
    }

    fn render_mastery(g:&Game<'_>,b:&mut HudBatch,c:&Client,m:[f32;2],counts:&[u32;NP]) {
        let ui=Layout::new(b.width,b.height);
        let p=c.prof;
        let main=main_set(&c.order);
        let ready=unlocked(tree(),&c.order,counts,p);
        let (free,general)=c.left(counts);
        let old=c.mastery.choice[p];
        let can=ready && (old==0 || free[p]>0 || general>0);
        let share=share_of(&main,Some(p));
        g.native_fill(b,[0.,TABS_H,b.width,b.height-TABS_H-BAR],0xA8080712);
        let bg=[ui.x,ui.y,ui.w,ui.h];
        g.native_fill(b,bg,0xF8151025);
        border(g,b,bg,0x685887);
        for j in 0..NP {
            let r=ui.row(j);
            let [x,y,w,h]=r;
            let chosen=c.mastery.choice[j]!=0;
            let shade=if j==p {0xFF47365F} else if inside(m,r) {0xFF302748} else {0xFF211B34};
            g.native_fill(b,r,shade);
            if j==p {g.native_fill(b,[x,y,2.,h],0xFFFFCE69);}
            let color=if chosen {AQUA} else if unlocked(tree(),&c.order,counts,j) {GOLD} else {0xABA3C7};
            if let Some(&(_,ic))=tree().ring.iter().find(|(q,_)|*q==j) {
                let _=g.classic_sprite(b,SPRITE,icon_src(ic),[x+4.,y+(h-12.)/2.,12.,12.]);
            }
            let status=if chosen {"*".to_string()}else{counts[j].to_string()};
            let sw=g.classic_width(&status);
            label(g,b,prof_name(j),x+18.,y+(h-8.)/2.,w-sw-26.,color);
            g.classic_text(b,&status,[x+w-sw-4.,y+(h-8.)/2.],color,true);
        }
        let x=ui.x+ui.left+6.;
        let w=ui.w-ui.left-13.;
        let title=format!("{}   /   {} {}",prof_name(p),counts[p],tr("узл.","nodes"));
        label(g,b,&title,x,ui.y+6.,w,GOLD);
        let hint=if !ready {
            tr("Нужны класс и 10 узлов в ветке","Requires class and 10 nodes")
        }else if old==0 {tr("Первый выбор бесплатный","First choice is free")}
        else if !can {tr("Для смены нужно 1 очко","Earn 1 point to switch")}
        else if free[p]>0 {tr("Смена за 1 очко профессии","Switch for 1 profession point")}
        else {tr("Смена за 1 общее очко","Switch for 1 general point")};
        label(g,b,hint,x,ui.y+18.,w,PALE);
        let rate=if main[p]{tr("Основная профессия","Main profession")}else if ready {tr("Побочная профессия","Side profession")}else{tr("Бонус для основной ветки","Main branch preview")};
        label(g,b,&format!("{rate}  {}%",if ready {(share*100.).round()}else{100.}),x,ui.y+28.,w,0x9E95BB);
        for k in 0..2 {
            let r=ui.card(k);
            let [x,y,w,_]=r;
            let pick=k as u8+1;
            let active=old==pick;
            let confirm=c.confirm==Some(pick);
            let a=ui.action(k);
            let Branch(ru,en,desc,eng,v)=&BRANCHES[p][k];
            g.native_fill(b,r,if active {0xFF153438}else{0xFF241E3A});
            border(g,b,r,if active {AQUA}else if confirm {GOLD}else{0x4B4066});
            label(g,b,tr(ru,en),x+7.,y+6.,w-14.,if active {AQUA}else{GOLD});
            let units=matches!((p,pick),(P_COOK,2)|(P_BUILDER,1));
            let amount=v*(if ready {share}else{1.})*(if units {1.}else{100.});
            let desc=format!("+{}{} {}",(amount*100.).round()/100.,if units {""}else{"%"},tr(desc,eng));
            for (j,text) in wrap(g,&desc,w-14.).iter().enumerate() {
                let yy=y+19.+j as f32*10.;
                if yy+9.<=a[1] {g.classic_text(b,text,[x+7.,yy],PALE,true);}
            }
            let action=if active {tr("Выбрано","Selected")}
                else if !ready {tr("Закрыто","Locked")}
                else if confirm {tr("Подтвердить за 1 очко","Confirm for 1 point")}
                else if old==0 {tr("Выбрать","Choose")}
                else {tr("Сменить","Switch")};
            button(g,b,a,m,action,!active && can,if confirm {GOLD}else{AQUA});
        }
    }

    fn mastery_click(c:&mut Client,w:f32,h:f32,m:[f32;2]) {
        let ui=Layout::new(w,h);
        let last=c.confirm.take();
        if let Some(p)=(0..NP).find(|&j|inside(m,ui.row(j))) {c.prof=p;return}
        let p=c.prof;
        let counts=prof_counts(&c.order);
        let Some(k)=(0..2).find(|&k|inside(m,ui.action(k))) else{return};
        let pick=k as u8+1;
        let old=c.mastery.choice[p];
        let (free,general)=c.left(&counts);
        if !unlocked(tree(),&c.order,&counts,p) || old==pick {return}
        if old!=0 {
            if free[p]==0 && general==0 {return}
            if last!=Some(pick) {c.confirm=Some(pick);return}
        }
        c.out.push((CH_ASK,vec![3,p as u8,old,pick]));
    }

    pub fn render(game: &Game<'_>, b: &mut HudBatch, screen: &NativeScreenView<'_>) {
        if !mine(game, screen) {
            return;
        }
        let mut guard = lock(&CLIENT);
        let Some(c) = guard.as_mut() else { return };
        let t = tree();
        let (w, h) = (b.width, b.height);
        let m = screen.mouse;
        if !c.centered {
            c.centered = true;
            if let Some(i) = c.learned.iter().position(|&l| l) {
                c.cam = [t.skills[i].x, t.skills[i].y];
            }
        }
        if let Some((from, cam, moved)) = &mut c.drag {
            let d = [m[0] - from[0], m[1] - from[1]];
            if d[0].abs() + d[1].abs() > 3.0 {
                *moved = true;
            }
            if *moved && c.tab == 0 {
                c.cam = [cam[0] - d[0] / c.zoom, cam[1] - d[1] / c.zoom];
            }
        }
        game.native_fill(b, [0.0, 0.0, w, h], 0xFF0A0612);
        let side = w.max(h);
        let _ = game
            .classic_sprite(
                b,
                SPRITE,
                t.bg,
                [(w - side) / 2.0, (h - side) / 2.0, side, side],
            );
        let counts = prof_counts(&c.learned_list());
        let mut hover = None;
        if c.tab == 1 {
            render_synergies(game, b, c, m);
        } else if c.tab == 2 {
            render_jewelry(game, b, c, m);
        } else if c.tab==3 {
            render_mastery(game,b,c,m,&counts);
        } else {
            if c.route.steps.is_empty() || !inside(m,route_rect(w)) {
                hover = c.hovered(w, h, m);
            }
            let on = |p: [f32; 2], r: f32| {
                p[0] > -r && p[1] > -r && p[0] < w + r && p[1] < h + r
            };
            for (i, s) in t.skills.iter().enumerate() {
                let p0 = c.at(w, h, [s.x, s.y]);
                for (links, long, one_way) in [
                    (&s.direct, false, false),
                    (&s.long, true, false),
                    (&s.one_way, false, true),
                ] {
                    for &j in links {
                        let o = &t.skills[j as usize];
                        let p1 = c.at(w, h, [o.x, o.y]);
                        if long && hover != Some(i) && hover != Some(j as usize) {
                            continue;
                        }
                        if !on(p0, 0.0) && !on(p1, 0.0) && !long {
                            continue;
                        }
                        let both = c.learned[i] && c.learned[j as usize];
                        let one = c.learned[i] || c.learned[j as usize];
                        let colour = match (long, both, one) {
                            (true, ..) => 0xA08A6AFF,
                            (_, true, _) => 0xFFE8B84A,
                            (_, _, true) => 0xFF8A7A5A,
                            _ if one_way => 0xFF5A4A72,
                            _ => 0xFF3E3A48,
                        };
                        line(
                            game,
                            b,
                            p0,
                            p1,
                            (if both { 3.0 } else { 2.0 }) * c.zoom.clamp(0.6, 1.6),
                            colour,
                        );
                    }
                }
            }
            route_lines(game,b,c);
            let blink = (c.born.elapsed().as_millis() / 500) % 2 == 0;
            for (i, s) in t.skills.iter().enumerate() {
                let p = c.at(w, h, [s.x, s.y]);
                let size = s.size * c.zoom;
                if !on(p, size) {
                    continue;
                }
                let Some(&[fx, fy, fw, fh]) = t.frames.get(s.frame) else { continue };
                let dst = [p[0] - size / 2.0, p[1] - size / 2.0, size, size];
                let _ = game.classic_sprite(b, SPRITE, [fx, fy, fw, fh], dst);
                let icon = size / 2.0;
                let _ = game
                    .classic_sprite(
                        b,
                        SPRITE,
                        icon_src(s.icon),
                        [p[0] - icon / 2.0, p[1] - icon / 2.0, icon, icon],
                    );
                if c.learned[i] || (blink && !c.learned[i] && c.can_learn(i, &counts)) {
                    let _ = game
                        .classic_sprite(b, SPRITE, [fx + fw * 2.0, fy, fw, fh], dst);
                }
            }
            route_nodes(game,b,c);
            draw_route(game,b,c,m);
        }
        for (k, label) in [
            tr("Древо", "Tree"),
            tr("Синергии", "Synergies"),
            tr("Бижутерия", "Jewelry"),
            tr("Мастерство","Mastery"),
        ]
            .into_iter()
            .enumerate()
        {
            let r = tab_rect(k,w);
            let on = c.tab as usize == k;
            let hot = inside(m, r);
            game.native_fill(
                b,
                r,
                if on { 0xFF5A4A8A } else if hot { 0xFF3A2A5A } else { 0xE0201830 },
            );
            let lw = game.classic_width(label);
            game.classic_text(
                b,
                label,
                [r[0] + (r[2] - lw) / 2.0, r[1] + 3.0],
                if on { 0xFFFFFF } else { 0xB0A8C8 },
                true,
            );
        }
        let hint = if c.tab==3 {tr("10 узлов с классом открывают выбор. O — древо","10 nodes including class unlock a choice. O: tree")}
        else if c.tab==1 {tr("Наведите на связь между профессиями","Hover over a link")}
        else if c.tab == 2 {
            tr(
                "O — древо, J или Esc — закрыть",
                "O: the tree, J or Esc closes",
            )
        } else {
            tr(
                "ПКМ — путь, ЛКМ — изучить или двигать, колесо — масштаб, Esc — закрыть",
                "Right-click for path, left-click to learn or drag, wheel to zoom, Esc to close",
            )
        };
        if 378.0 + game.classic_width(hint) < w {
            game.classic_text(b, hint, [378.0, 5.0], 0x8A8A9A, true);
        }
        game.native_fill(b, [0.0, h - BAR, w, BAR], 0xE0100818);
        game.native_fill(b, [0.0, h - BAR, w, 1.0], 0xFF3A2A5A);
        let (free_by, general) = c.left(&counts);
        let main = main_set(&c.learned_list());
        let points = format!("{}: {}", tr("Общие", "General"), general);
        game.classic_text(b, &points, [6.0, h - BAR + 11.0], 0xFFE8B8, true);
        let mut chip_hover = None;
        for (k, &(p, icon)) in t.ring.iter().enumerate() {
            let r = chip_rect(k, w, h, c.xp_buy);
            let hot = inside(m, r);
            if hot {
                chip_hover = Some(p);
            }
            game.native_fill(b, r, if hot { 0xFF3A2A5A } else { 0xC0201830 });
            if main[p] {
                game.native_fill(b, [r[0], r[1], r[2], 1.0], 0xFFE8B84A);
            }
            let _ = game
                .classic_sprite(
                    b,
                    SPRITE,
                    icon_src(icon),
                    [r[0] + 1.0, r[1] + 3.0, 10.0, 10.0],
                );
            let free = free_by[p];
            let n = format!("{free}");
            game.classic_text(
                b,
                &n,
                [r[0] + 12.0, r[1] + 4.0],
                if free > 0 { 0x55FF55 } else { 0x9A9AAA },
                true,
            );
            let share = if c.need[p] > 0.0 {
                (c.cur[p] / c.need[p]).clamp(0.0, 1.0)
            } else {
                1.0
            };
            game.native_fill(
                b,
                [r[0] + 2.0, r[1] + r[3] - 4.0, r[2] - 4.0, 2.0],
                0xFF2A2436,
            );
            game.native_fill(
                b,
                [r[0] + 2.0, r[1] + r[3] - 4.0, (r[2] - 4.0) * share, 2.0],
                0xFFE8B84A,
            );
        }
        if c.xp_buy {
            let r = buy_rect(w, h);
            let can = c.bought < c.max && c.xp >= c.cost;
            let hot = inside(m, r) && can;
            game.native_fill(
                b,
                r,
                if hot { 0xFF5A4A8A } else if can { 0xFF3A2A5A } else { 0xFF24202C },
            );
            let label = if c.bought >= c.max {
                tr("Все очки куплены", "Every point is bought").to_owned()
            } else {
                format!(
                    "{}: {}/{}", tr("Очко за опыт", "Point for XP"), c.xp, c
                    .cost
                )
            };
            let lw = game.classic_width(&label);
            game.classic_text(
                b,
                &label,
                [r[0] + (r[2] - lw) / 2.0, r[1] + 5.0],
                if can { 0xFFFFFF } else { 0x808080 },
                true,
            );
        }
        if let Some((text, at)) = &c.note {
            if at.elapsed().as_secs_f32() < 3.0 {
                let tw = game.classic_width(text);
                game.native_fill(
                    b,
                    [(w - tw) / 2.0 - 6.0, 20.0, tw + 12.0, 16.0],
                    0xE0401010,
                );
                game.classic_text(b, text, [(w - tw) / 2.0, 24.0], 0xFFB0B0, true);
            }
        }
        if let Some(p) = chip_hover {
            let free = free_by[p];
            let kind = if main[p] {
                tr("основная", "main")
            } else {
                tr("побочная", "side")
            };
            let mut rows = vec![
                (format!("{} ({kind})", prof_name(p)), 0xFFD86A), (format!("{}: {}/{}",
                tr("Очков заработано", "Points earned"), c.earned[p], c
                .prof_max), 0xD0C8E0), (format!("{}: {}", tr("Свободно", "Free"),
                free), if free > 0 { 0x55FF55 } else { 0x9A9AAA }),
            ];
            if c.need[p] > 0.0 {
                rows.push((
                    format!(
                        "{}: {:.1}/{:.0}", tr("До следующего",
                        "To the next"), c.cur[p], c.need[p]
                    ),
                    0xB0B0B0,
                ));
            }
            if let Some(cls) = t
                .skills
                .iter()
                .find(|s| s.id == format!("{}_class", PROFS[p]))
            {
                for (text, flag) in &cls.lines[lang()] {
                    if *flag == 2
                        && (text.starts_with("Очки") || text.starts_with("Points"))
                    {
                        rows.extend(
                            wrap(game, text, 230.0).into_iter().map(|l| (l, 0x9CB4FF)),
                        );
                    }
                }
            }
            if c.bond > 0 {
                rows.push((
                    format!(
                        "{} ×{}",
                        tr("Рядом напарники другой профессии",
                        "Partners of another profession near"), c.bond
                    ),
                    0x8AD8FF,
                ));
            }
            panel(game, b, &rows, m);
        } else if let (Some(i), true) = (hover, c.drag.as_ref().is_none_or(|d| !d.2)) {
            tooltip(game, b, c, i, m);
        }
    }
    pub fn press(
        game: &Game<'_>,
        screen: &NativeScreenView<'_>,
        button: i32,
        canceled: &mut bool,
    ) {
        if !mine(game, screen) {
            return;
        }
        *canceled = true;
        let mut guard = lock(&CLIENT);
        let (Some(c), Some(r)) = (guard.as_mut(), game.renderer.as_ref()) else {
            return
        };
        let b = HudBatch::new([r.config.width, r.config.height],game.settings.gui_scale_inputs());
        if button==1 && c.tab==0 {
            if !c.route.steps.is_empty() && inside(screen.mouse,route_rect(b.width)) {return}
            if let Some(i)=c.hovered(b.width,b.height,screen.mouse).filter(|&i|!c.learned[i]) {
                let goal=if c.mastery.goal==Some(i as u16){NONE}else{i as u16};
                let [lo,hi]=goal.to_le_bytes();
                c.out.push((CH_ASK,vec![2,lo,hi]));
            }
            return;
        }
        if button!=0 {return}
        c.drag=None;
        for k in 0..4 {
            if inside(screen.mouse, tab_rect(k,b.width)) {
                c.confirm=None;
                if k==3 && c.tab!=3 {
                    let n=prof_counts(&c.order);
                    if let Some(p)=(0..NP).filter(|&p|n[p]>0).max_by_key(|&p|n[p]) {c.prof=p;}
                }
                if k == 2 && c.tab != 2 {
                    c.out.push((CH_JACT, vec![2]));
                }
                c.tab = k as u8;
                return;
            }
        }
        if c.tab == 2 {
            jewelry_click(game, c, b.width, b.height, screen.mouse);
            return;
        }
        if c.tab==3 {mastery_click(c,b.width,b.height,screen.mouse);return}
        if c.tab==0 && route_click(c,b.width,screen.mouse) {return}
        if c.xp_buy && inside(screen.mouse, buy_rect(b.width, b.height)) {
            if c.bought < c.max && c.xp >= c.cost {
                c.out.push((CH_BUY, Vec::new()));
                c.refresh_at = Some(
                    Instant::now() + std::time::Duration::from_millis(400),
                );
            }
            return;
        }
        c.drag = Some((screen.mouse, c.cam, false));
    }
    pub fn release(game: &Game<'_>, screen: &NativeScreenView<'_>, canceled: &mut bool) {
        if !mine(game, screen) {
            return;
        }
        *canceled = true;
        let mut guard = lock(&CLIENT);
        let (Some(c), Some(r)) = (guard.as_mut(), game.renderer.as_ref()) else {
            return
        };
        let Some((_, _, moved)) = c.drag.take() else { return };
        if moved || c.tab != 0 {
            return;
        }
        let b = HudBatch::new([r.config.width, r.config.height],game.settings.gui_scale_inputs());
        if let Some(i) = c.hovered(b.width, b.height, screen.mouse) {
            let counts = prof_counts(&c.learned_list());
            if !c.learned[i] && c.can_learn(i, &counts) {
                c.out.push((CH_LEARN, (i as u16).to_le_bytes().to_vec()));
            }
        }
    }
    pub fn scroll(
        game: &Game<'_>,
        screen: &NativeScreenView<'_>,
        delta: [f64; 2],
        canceled: &mut bool,
    ) {
        if !mine(game, screen) {
            return;
        }
        *canceled = true;
        let mut guard = lock(&CLIENT);
        let (Some(c), Some(r)) = (guard.as_mut(), game.renderer.as_ref()) else {
            return
        };
        if c.tab != 0 {
            return;
        }
        let b = HudBatch::new([r.config.width, r.config.height],game.settings.gui_scale_inputs());
        let m = screen.mouse;
        let under = [
            c.cam[0] + (m[0] - b.width / 2.0) / c.zoom,
            c.cam[1] + (m[1] - b.height / 2.0) / c.zoom,
        ];
        c.zoom = (c.zoom * 1.15f32.powf(delta[1].clamp(-4.0, 4.0) as f32))
            .clamp(0.2, 5.0);
        c.cam = [
            under[0] - (m[0] - b.width / 2.0) / c.zoom,
            under[1] - (m[1] - b.height / 2.0) / c.zoom,
        ];
    }
    /// A key over our screen: O closes it as Escape does (from the jewelry: back to the tree); J shows the
    /// jewelry, or closes it there.
    pub fn screen_key(
        game: &Game<'_>,
        screen: &NativeScreenView<'_>,
        key: &str,
        canceled: &mut bool,
    ) {
        if !mine(game, screen) || !matches!(key, "key.keyboard.o" | "key.keyboard.j") {
            return;
        }
        *canceled = true;
        if let Some(c) = lock(&CLIENT).as_mut() {
            match (key, c.tab) {
                ("key.keyboard.o", 1..=3) => {c.tab=0;c.confirm=None;},
                ("key.keyboard.j", t) if t != 2 => {
                    c.tab = 2;
                    c.out.push((CH_JACT, vec![2]));
                }
                _ => c.close = true,
            }
        }
    }
    /// A key in the world: O asks the server for the tree, J for the tree on its jewelry tab.
    pub fn key(game: &mut Game<'_>, key: &str, pressed: bool) {
        if !pressed || !matches!(key, "key.keyboard.o" | "key.keyboard.j")
            || !game.native_window() || !game.playing()
        {
            return;
        }
        let jewelry = key == "key.keyboard.j";
        if let Some(c) = lock(&CLIENT).as_mut() {
            c.want_tab = Some(if jewelry { 2 } else { 0 });
        }
        if jewelry {
            let _ = game.native_net_send_to_server(CH_JACT, &[2]);
        }
        let _ = game.native_net_send_to_server(CH_ASK, &[]);
    }
    pub fn net_from_server(game: &mut Game<'_>, channel: &str, data: &[u8]) {
        
        match channel {
            CH_NOTE => {
                let mut guard = lock(&CLIENT);
                let c = guard.get_or_insert_with(Client::new);
                c.note = Some((
                    String::from_utf8_lossy(data).into_owned(),
                    Instant::now(),
                ));
            }
            CH_POINT if data.len() >= 2 => {
                let p = data[0] as usize;
                if p < NP {
                    let mut guard = lock(&CLIENT);
                    let c = guard.get_or_insert_with(Client::new);
                    let text = format!(
                        "+{} {}: {}", data[1], tr("очко", "point"), prof_name(p)
                    );
                    c.toast = Some((text, Instant::now()));
                }
            }
            CH_JEWEL => {
                let mut guard = lock(&CLIENT);
                jewel_state(guard.get_or_insert_with(Client::new), data);
            }
            CH_BOND if !data.is_empty() => {
                let mut guard = lock(&CLIENT);
                guard.get_or_insert_with(Client::new).bond = data[0] as u32;
            }
            CH_STATE if data.len() >= 21 => {
                let u16at = |i: usize| {
                    data
                        .get(i..i + 2)
                        .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as u32)
                };
                let u32at = |i: usize| {
                    data
                        .get(i..i + 4)
                        .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                };
                let f32at = |i: usize| f32::from_bits(u32at(i));
                let open = data[0] == 1;
                {
                    let mut guard = lock(&CLIENT);
                    let c = guard.get_or_insert_with(Client::new);
                    c.general = i16::from_le_bytes([data[1], data[2]]) as i32;
                    (c.bought, c.max, c.cost, c.xp) = (
                        u16at(3),
                        u16at(5),
                        u32at(7),
                        u32at(11),
                    );
                    c.xp_buy = data[15] == 1;
                    c.prof_max = u16at(16);
                    let side = f32at(18) as f64;
                    if side > 0.0 && side <= 1.0 {
                        SIDE_SHARE.store(side.to_bits(), Ordering::Relaxed);
                    }
                    let mut at = 22;
                    for p in 0..NP {
                        c.earned[p] = u16at(at);
                        c.cur[p] = f32at(at + 2);
                        c.need[p] = f32at(at + 6);
                        at += 10;
                    }
                    c.learned.iter_mut().for_each(|l| *l = false);
                    let n = u16at(at) as usize;
                    at += 2;
                    c.order.clear();
                    for k in 0..n {
                        let id=u16at(at+k*2) as usize;
                        if let Some(l)=c.learned.get_mut(id) {
                            if !*l {c.order.push(id as u16);}
                            *l=true;
                        }
                    }
                    c.mastery=Mastery::decode(data.get(at+n*2..).unwrap_or_default(),c.learned.len());
                    c.route=shortest(tree(),&c.learned,c.mastery.goal);
                    c.confirm=None;
                    if open {
                        c.drag = None;
                        c.close = false;
                        if let Some(t) = c.want_tab.take() {
                            c.tab = t;
                        }
                    }
                }
                if open && game.mod_screen() != Some(MOD) {
                    if let Some(rgba) = atlas() {
                        game.mod_image(1024, 1024, rgba);
                    }
                    game.mod_screen_open(MOD);
                }
            }
            _ => {}
        }
    }
    /// `native_hud` (client): the bond badge in the top right corner, a "+1 point" over the hotbar.
    pub fn hud(
        game: &mut Game<'_>,
        b: &mut HudBatch,
        corners: &mut horizon_client::extras_hud::Corners,
    ) {
        use horizon_client::extras::Corner;
        let (bond, toast) = {
            let guard = lock(&CLIENT);
            let Some(c) = guard.as_ref() else { return };
            (c.bond, c.toast.clone().filter(|t| t.1.elapsed().as_secs_f32() < 3.0))
        };
        if bond > 0 && game.native_corner_shown(Corner::TopRight) {
            let text = format!("{} ×{}", tr("Напарники", "Partners"), bond);
            let w = game.classic_width(&text) + 8.0;
            let (x, y) = corners.place(Corner::TopRight, w, 12.0);
            game.native_fill(b, [x, y, w, 12.0], 0x80102030);
            game.classic_text(b, &text, [x + 4.0, y + 2.0], 0x8AD8FF, true);
        }
        if let Some((text, _)) = toast {
            let tw = game.classic_width(&text);
            let (x, y) = ((b.width - tw) / 2.0, b.height - 72.0);
            game.native_fill(b, [x - 4.0, y - 2.0, tw + 8.0, 12.0], 0x80201030);
            game.classic_text(b, &text, [x, y], 0xFFE8B84A & 0xFFFFFF, true);
        }
    }
    fn client_tick(game: &mut Game<'_>) {
        let ru = game.settings.language.to_lowercase().starts_with("ru");
        CLIENT_RU.store(ru, Ordering::Relaxed);
        let (out, close) = {
            let mut guard = lock(&CLIENT);
            if guard.is_none() && game.playing() {
                let mut c = Client::new();
                c.out.push((CH_ASK, vec![0]));
                c.out.push((CH_JACT, vec![2]));
                *guard = Some(c);
            }
            let Some(c) = guard.as_mut() else { return };
            if c.refresh_at.is_some_and(|t| Instant::now() >= t) {
                c.refresh_at = None;
                c.out.push((CH_ASK, vec![0]));
            }
            (std::mem::take(&mut c.out), std::mem::take(&mut c.close))
        };
        for (channel, data) in out {
            let _ = game.native_net_send_to_server(channel, &data);
        }
        if close {
            game.mod_screen_close(MOD);
        } else if game.mod_screen() == Some(MOD) {
            let due = lock(&CLIENT)
                .as_mut()
                .is_some_and(|c| {
                    let due = c.atlas_at.elapsed() >= std::time::Duration::from_secs(1);
                    if due {
                        c.atlas_at = Instant::now();
                    }
                    due
                });
            if let (true, Some(rgba)) = (due, atlas()) {
                game.mod_image(1024, 1024, rgba);
            }
        }
    }
    pub fn tick(game: &mut Game<'_>) {
        if game.native_window() {
            client_tick(game);
            
        }
    }
    /// `native_server_tick`: the server's work at the end of each tick, where no player's state is
    /// swapped in (commands, such as the attribute modifiers, don't run while one is).
    pub fn server_tick_hook(game: &mut Game<'_>, phase: ServerTickPhase) {
        if matches!(phase, ServerTickPhase::ServerTickEnd { .. })
            && game.lan_acting.is_none()
        {
            server_tick(game);
        }
    }
    fn tr_l(l: usize, r: &str, e: &str) -> String {
        if l == 0 { r.to_owned() } else { e.to_owned() }
    }
    /// A crafted item's line in its tooltip.
    fn crafted_line(f: &Fx, l: usize) -> String {
        let pct = |v: f64| format!("{:+}%", (v * 1000.0).round() / 10.0);
        let num = |v: f64| format!("{:+}", (v * 100.0).round() / 100.0);
        let attr = |a: &str| -> String {
            let name = match (kind_of(a), l) {
                ("armor", 0) => "Броня",
                ("armor_toughness", 0) => "Твёрдость брони",
                ("max_health", 0) => "Макс. здоровье",
                ("attack_damage", 0) => "Урон",
                ("attack_speed", 0) => "Скорость атаки",
                ("movement_speed", 0) => "Скорость",
                ("armor", _) => "Armor",
                ("armor_toughness", _) => "Armor Toughness",
                ("max_health", _) => "Max Health",
                ("attack_damage", _) => "Attack Damage",
                ("attack_speed", _) => "Attack Speed",
                ("movement_speed", _) => "Speed",
                (o, _) => o,
            };
            name.to_owned()
        };
        let ru = l == 0;
        match f.kind {
            Kind::DrawSpeed => format!("{} {}",pct(f.v),if ru {"Скорость натяжения"} else {"Draw speed"}),
            Kind::Attr if f.op == 0 => format!("{} {}", num(f.v), attr(& f.attr)),
            Kind::Attr => format!("{} {}", pct(f.v), attr(& f.attr)),
            Kind::Evasion => {
                format!(
                    "{} {}", num(f.v), if ru { "Уклонение" } else { "Evasion" }
                )
            }
            Kind::Blocking => {
                format!(
                    "{} {}", num(f.v), if ru { "Блокирование" } else {
                    "Blocking" }
                )
            }
            Kind::Stealth => {
                format!(
                    "{} {}", num(f.v), if ru { "Скрытность" } else { "Stealth"
                    }
                )
            }
            Kind::Crit => {
                format!(
                    "{} {}", pct(f.v), if ru { "Шанс крита" } else {
                    "Critical Hit Chance" }
                )
            }
            Kind::Dur => {
                format!(
                    "{} {}", pct(f.v), if ru { "Прочность" } else { "Durability"
                    }
                )
            }
            Kind::Heal => {
                format!(
                    "{} {}", num(f.v), if ru { "здоровья за удар" } else {
                    "life on hit" }
                )
            }
            Kind::Dmg if f.tc == Tc::Burn => {
                format!(
                    "{} {}", pct(f.v), if ru { "урона по горящим" } else {
                    "Damage to burning" }
                )
            }
            Kind::Dmg if f.tc == Tc::Poison => {
                format!(
                    "{} {}", pct(f.v), if ru { "урона по отравленным" }
                    else { "Damage to poisoned" }
                )
            }
            Kind::Dmg => {
                format!("{} {}", pct(f.v), if ru { "Урон" } else { "Damage" })
            }
            Kind::LootDup if f.e == "fishing" => {
                format!(
                    "{} {}", pct(f.v), if ru { "шанс на двойной улов" }
                    else { "Chance of double catch" }
                )
            }
            Kind::LootDup => {
                format!(
                    "{} {}", pct(f.v), if ru {
                    "шанс на двойную добычу с мобов" } else {
                    "Chance of double mob loot" }
                )
            }
            Kind::Ignite => {
                format!(
                    "{} {}", pct(f.v), if ru { "шанс поджечь" } else {
                    "Chance to ignite" }
                )
            }
            Kind::CritDmg => {
                format!(
                    "{} {}", pct(f.v), if ru { "Крит. урон" } else {
                    "Critical Hit Damage" }
                )
            }
            Kind::InHeal => {
                format!(
                    "{} {}", pct(f.v), if ru { "Входящее лечение" } else {
                    "Incoming Healing" }
                )
            }
            Kind::Arrow => {
                format!(
                    "{} {}", pct(f.v), if ru { "шанс вернуть стрелу" }
                    else { "Arrow retrieval chance" }
                )
            }
            Kind::XpPerMinute => {
                format!(
                    "{} {}", num(f.v), if ru { "опыта в минуту" } else {
                    "Experience per minute" }
                )
            }
            Kind::QCap => {
                format!(
                    "{} {}", num(f.v), if ru { "вместимость колчана" }
                    else { "Quiver capacity" }
                )
            }
            _ => String::new(),
        }
    }
    const GEM_NS: &str = "kotost_gems";
    const GEM_TYPES: [&str; 5] = ["citrine", "iriscite", "jade", "ruby", "sapphire"];
    const CLASS_ORDER: [&str; 8] = [
        "weapon",
        "tool",
        "helmet",
        "chestplate",
        "leggings",
        "boots",
        "shield",
        "jewelry",
    ];
    const MAX_SOCKETS: u32 = 3;
    struct GemLine {
        text: [String; 2],
        fx: Option<Fx>,
    }
    struct Gem {
        id: String,
        tier: u8,
        color: u32,
        name: [String; 2],
        by_class: HashMap<String, GemLine>,
        /// Iriscite: one of these, rolled when it goes in.
        random: Vec<GemLine>,
        /// Vacucite: it empties the item's sockets.
        removal: bool,
    }
    struct Gems {
        list: Vec<Gem>,
        classes: HashMap<String, [String; 2]>,
        ui: HashMap<String, [String; 2]>,
    }
    fn gems() -> &'static Gems {
        static GEMS: OnceLock<Gems> = OnceLock::new();
        GEMS.get_or_init(|| {
            use serde_json::Value;
            let doc: Value = serde_json::from_slice(
                    GEMS_DATA,
                )
                .unwrap_or(Value::Null);
            let s = |v: &Value| v.as_str().unwrap_or("").to_owned();
            let pair = |v: &Value| [s(&v[0]), s(&v[1])];
            let line = |v: &Value| GemLine {
                text: [s(&v["ru"]), s(&v["en"])],
                fx: parse_fx(&v["fx"]),
            };
            let pairs = |v: &Value| -> HashMap<String, [String; 2]> {
                v.as_object()
                    .map(|o| o.iter().map(|(k, v)| (k.clone(), pair(v))).collect())
                    .unwrap_or_default()
            };
            let list = doc["gems"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|g| Gem {
                            id: s(&g["id"]),
                            tier: g["t"].as_u64().unwrap_or(0) as u8,
                            color: g["col"].as_u64().unwrap_or(0xFFFFFF) as u32,
                            name: [s(&g["ru"]), s(&g["en"])],
                            by_class: g["cls"]
                                .as_object()
                                .map(|o| {
                                    o.iter().map(|(k, v)| (k.clone(), line(v))).collect()
                                })
                                .unwrap_or_default(),
                            random: g["rnd"]
                                .as_array()
                                .map(|a| a.iter().map(&line).collect())
                                .unwrap_or_default(),
                            removal: g["rm"].as_u64() == Some(1),
                        })
                        .collect()
                })
                .unwrap_or_default();
            Gems {
                list,
                classes: pairs(&doc["classes"]),
                ui: pairs(&doc["ui"]),
            }
        })
    }
    fn gem(id: &str) -> Option<&'static Gem> {
        gems().list.iter().find(|g| g.id == id)
    }
    /// The gem an item id (`kotost_gems:ruby_3`) is.
    fn gem_of(item: &str) -> Option<&'static Gem> {
        gem(item.strip_prefix(GEM_NS)?.strip_prefix(':')?)
    }
    /// Which of a gem's bonuses an item with sockets takes; None for an item without sockets.
    fn gem_class(item: &str) -> Option<&'static str> {
        if let Some(j) = jewel_kind(item) {
            return (j != JKind::Quiver).then_some("jewelry");
        }
        let i = kind_of(item);
        Some(
            if is_type(item, "helmet") {
                "helmet"
            } else if is_type(item, "chestplate") {
                "chestplate"
            } else if is_type(item, "leggings") {
                "leggings"
            } else if is_type(item, "boots") {
                "boots"
            } else if i == "shield" {
                "shield"
            } else if is_type(item, "pickaxe") || is_type(item, "shovel") {
                "tool"
            } else if is_type(item, "sword") || is_type(item, "axe")
                || matches!(i, "bow" | "crossbow" | "trident" | "mace")
            {
                "weapon"
            } else {
                return None;
            },
        )
    }
    /// An item's own sockets, by its material: 1 to 3 (the tree's "more sockets" adds, up to 3).
    fn base_sockets(item: &str) -> u32 {
        if jewel_kind(item).is_some() {
            return 1;
        }
        let i = kind_of(item);
        if i.starts_with("diamond_") || i.starts_with("netherite_")
            || matches!(i, "trident" | "mace")
        {
            3
        } else if i.starts_with("iron_") || i.starts_with("copper_")
            || matches!(i, "bow" | "crossbow" | "shield")
        {
            2
        } else {
            1
        }
    }
    /// Whether an item of `class` gives its gems from `slot`: weapons and tools in the main hand, armour worn.
    fn slot_fits(slot: EquipmentSlot, class: &str) -> bool {
        use EquipmentSlot as S;
        match slot {
            S::MainHand => matches!(class, "weapon" | "tool" | "shield"),
            S::OffHand => class == "shield",
            S::Head => class == "helmet",
            S::Chest => class == "chestplate",
            S::Legs => class == "leggings",
            S::Feet => class == "boots",
            _ => false,
        }
    }
    fn worn(game: &Game<'_>, uuid: u128) -> Vec<(EquipmentSlot, ItemStack)> {
        use EquipmentSlot as S;
        [S::MainHand, S::OffHand, S::Head, S::Chest, S::Legs, S::Feet]
            .into_iter()
            .filter_map(|slot| {
                game
                    .native_player_equipment(uuid, slot)
                    .filter(|s| s.count > 0)
                    .map(|s| (slot, s))
            })
            .collect()
    }
    /// The gems in a player's worn and held items of type `ty` (the tree's "if you have gems in ...").
    fn gems_in(game: &Game<'_>, uuid: u128, ty: &str) -> usize {
        worn(game, uuid)
            .iter()
            .filter(|(slot, s)| {
                is_type(&s.item, ty)
                    && gem_class(&s.item).is_some_and(|c| slot_fits(*slot, c))
            })
            .map(|(_, s)| read_sockets(s).1.len())
            .sum()
    }
    #[derive(Clone)]
    struct Socketed {
        id: String,
        opt: i32,
        pow: f32,
    }
    use horizon_core::nbt::{Compound, JavaString, Tag};
    pub(super) fn tag_num(t: &Tag) -> Option<f64> {
        Some(
            match t {
                Tag::Byte(v) => *v as f64,
                Tag::Short(v) => *v as f64,
                Tag::Int(v) => *v as f64,
                Tag::Long(v) => *v as f64,
                Tag::Float(b) => f32::from_bits(*b) as f64,
                Tag::Double(b) => f64::from_bits(*b),
                _ => return None,
            },
        )
    }
    /// The sockets an item was given (None: none yet, its material's count then) and the gems in them.
    fn read_sockets(stack: &ItemStack) -> (Option<u32>, Vec<Socketed>) {
        let key = |k: &str| JavaString::from(k);
        let Some(Tag::Compound(c)) = stack
            .custom_data()
            .and_then(|d| d.get(&key(GEM_NS))) else {
            return (None, Vec::new());
        };
        let cap = c
            .get(&key("sockets"))
            .and_then(tag_num)
            .map(|n| n.clamp(0.0, 9.0) as u32);
        let mut list = Vec::new();
        if let Some(Tag::List(items)) = c.get(&key("gems")) {
            for t in items {
                let Tag::Compound(g) = t else { continue };
                let Some(Tag::String(id)) = g.get(&key("id")) else { continue };
                list.push(Socketed {
                    id: id.to_string_lossy(),
                    opt: g.get(&key("opt")).and_then(tag_num).unwrap_or(-1.0) as i32,
                    pow: g.get(&key("pow")).and_then(tag_num).unwrap_or(1.0) as f32,
                });
            }
        }
        (cap, list)
    }
    fn write_sockets(stack: &mut ItemStack, cap: u32, list: &[Socketed]) {
        let key = |k: &str| JavaString::from(k);
        let mut data: Compound = stack.custom_data().cloned().unwrap_or_default();
        let gems = list
            .iter()
            .map(|s| {
                Tag::Compound(
                    Compound::from([
                        (key("id"), Tag::String(key(&s.id))),
                        (key("opt"), Tag::Int(s.opt)),
                        (key("pow"), Tag::Float(s.pow.to_bits())),
                    ]),
                )
            })
            .collect();
        data.insert(
            key(GEM_NS),
            Tag::Compound(
                Compound::from([
                    (key("sockets"), Tag::Int(cap as i32)),
                    (key("gems"), Tag::List(gems)),
                ]),
            ),
        );
        stack.data_mut().set_other("minecraft:custom_data", Some(Tag::Compound(data)));
    }
    /// The bonus a socketed gem gives an item of `class`.
    fn socket_line(s: &Socketed, class: &str) -> Option<&'static GemLine> {
        let g = gem(&s.id)?;
        if g.random.is_empty() {
            g.by_class.get(class)
        } else {
            g.random.get(s.opt.max(0) as usize)
        }
    }
    /// The tree's gem power (an added share) and extra sockets for an item.
    fn gem_skills(uuid: u128, item: &str) -> (f64, u32) {
        let t = tree();
        let (mut power, mut sockets) = (0.0, 0.0);
        let learned = learned_of(uuid);
        let main = main_set(&learned);
        for i in learned {
            let Some(s) = t.skills.get(i as usize) else { continue };
            let share = share_of(&main, s.prof);
            for fx in &s.fx {
                let fits = fx.e == "any" || is_type(item, &fx.e);
                match fx.kind {
                    Kind::GemPower if fits => power += fx.v * share,
                    Kind::Sockets if fits => sockets += fx.v,
                    _ => {}
                }
            }
        }
        (power, sockets.max(0.0) as u32)
    }
    fn mix(parts: &[&[u8]]) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        for p in parts {
            for &b in *p {
                h = (h ^ b as u64).wrapping_mul(0x100000001b3);
            }
        }
        h
    }
    /// Any other anvil work: more durability back from a repair (the blacksmith), a cheaper anvil whose
    /// prior work penalty doesn't grow (the enchanter and the blacksmith's synergy). Both sides read the same skills.
    fn anvil_skills(
        player: u128,
        left: &ItemStack,
        output: &mut Option<ItemStack>,
        xp_cost: &mut i32,
    ) {
        let Some(out) = output.as_mut() else { return };
        let learned = learned_of(player);
        if learned.is_empty() {
            return;
        }
        let repair = learned_sum(&learned, Kind::Repair, None);
        if repair > 0.0 && out.item == left.item && out.damage < left.damage {
            let restored = (left.damage - out.damage) as f64;
            out.damage = out.damage.saturating_sub((restored * repair).round() as u32);
        }
        let mask = syn_mask(&learned);
        if has_syn(mask, S_GRAND) && *xp_cost > 1 {
            *xp_cost = ((*xp_cost as f64) * 0.85).round().max(1.0) as i32;
        }
        if has_syn(mask, S_ANVIL) {
            if *xp_cost > 1 {
                *xp_cost = ((*xp_cost as f64) * 0.7).round().max(1.0) as i32;
            }
            let before = left.repair_cost();
            if out.repair_cost() > before {
                out.data_mut().repair_cost = before;
            }
        }
    }
    /// `native_anvil_update` (the server's menu and the window's alike): an item with sockets on the
    /// left, a gem on the right. The result has the gem in its next free socket (a vacucite empties
    /// them), for 1 to 3 levels and one gem. Asked again for the same inputs, it answers the same.
    pub fn anvil_update(
        player: u128,
        left: &ItemStack,
        right: Option<&ItemStack>,
        output: &mut Option<ItemStack>,
        xp_cost: &mut i32,
        material_cost: &mut i32,
    ) {
        let Some(g) = right.and_then(|r| gem_of(&r.item)) else {
            anvil_skills(player, left, output, xp_cost);
            return;
        };
        let mut result = None;
        if gem_class(&left.item).is_some() && left.count == 1 {
            let (cap, mut list) = read_sockets(left);
            let (power, extra) = gem_skills(player, &left.item);
            let cap = cap
                .unwrap_or(0)
                .max((base_sockets(&left.item) + extra).min(MAX_SOCKETS));
            let changed = if g.removal {
                let any = !list.is_empty();
                list.clear();
                any
            } else if (list.len() as u32) < cap {
                let mut opt = -1;
                if !g.random.is_empty() {
                    let usable: Vec<usize> = g
                        .random
                        .iter()
                        .enumerate()
                        .filter(|(_, l)| l.fx.is_some())
                        .map(|(i, _)| i)
                        .collect();
                    let (who, n, dmg) = (
                        player.to_le_bytes(),
                        (list.len() as u32).to_le_bytes(),
                        left.damage.to_le_bytes(),
                    );
                    let h = mix(
                        &[
                            left.item.as_bytes(),
                            who.as_slice(),
                            n.as_slice(),
                            dmg.as_slice(),
                            g.id.as_bytes(),
                        ],
                    );
                    opt = usable
                        .get((h % usable.len().max(1) as u64) as usize)
                        .copied()
                        .unwrap_or(0) as i32;
                }
                list.push(Socketed {
                    id: g.id.clone(),
                    opt,
                    pow: (1.0 + power) as f32,
                });
                true
            } else {
                false
            };
            if changed {
                let mut out = left.clone();
                write_sockets(&mut out, cap, &list);
                result = Some(out);
            }
        }
        match result {
            Some(out) => {
                *output = Some(out);
                *xp_cost = 1 + g.tier as i32 / 2;
                *material_cost = 1;
            }
            None => {
                *output = None;
                *xp_cost = 0;
                *material_cost = 0;
            }
        }
    }
    /// Now and then a gem from an ore a player broke, never with Silk Touch (the caller checks).
    /// The dearer the ore, the likelier and the better (config: `gem_<ore>`).
    fn gem_drops(
        c: &Cfg,
        ore: &str,
        _uuid: u128,
        sn: &Snap,
        drops: &mut Vec<ItemStack>,
    ) {
        if drops.iter().any(|d| d.item.ends_with("_ore")) {
            return;
        }
        let Some(&(chance, lo, hi)) = c.gems.get(ore) else { return };
        let mut found = Vec::new();
        if rand01() < chance {
            let weights: Vec<f64> = (lo..=hi)
                .map(|t| 0.5f64.powi((t - lo) as i32))
                .collect();
            let mut r = rand01() * weights.iter().sum::<f64>();
            let mut tier = hi;
            for (k, w) in weights.iter().enumerate() {
                if r < *w {
                    tier = lo + k as u8;
                    break;
                }
                r -= w;
            }
            let kind = GEM_TYPES[((rand01() * GEM_TYPES.len() as f64) as usize)
                .min(GEM_TYPES.len() - 1)];
            found.push(format!("{GEM_NS}:{kind}_{tier}"));
        }
        if matches!(ore, "emerald" | "diamond") && rand01() < c.vacucite {
            found.push(format!("{GEM_NS}:vacucite_3"));
        }
        for id in found {
            let mut count = 1;
            for &(ch, x) in &sn.gem_loot {
                if rand01() < ch {
                    count += x.round().max(0.0) as u32;
                }
            }
            drops
                .push(ItemStack {
                    item: id.as_str().into(),
                    count,
                    damage: 0,
                    extra: None,
                });
        }
    }
    /// `native_tooltip` (client): a gem's bonus for each kind of item; an item's sockets and its gems.
    /// Grey: a bonus this version doesn't run yet.
    pub fn item_tooltip(
        game: &Game<'_>,
        stack: &ItemStack,
        lines: &mut Vec<(Text, u32)>,
    ) {
        const GRAY: u32 = 0xAAAAAA;
        const DARK: u32 = 0x666666;
        let l = if game.settings.language.to_lowercase().starts_with("ru") {
            0
        } else {
            1
        };
        let d = gems();
        let ui = |k: &str| d.ui.get(k).map(|p| p[l].clone()).unwrap_or_default();
        
        let mut add = |s: String, color: u32| {
            lines.push((Text::literal(s.as_str()).with_color(color), u32::MAX))
        };
        if let Some(g) = gem_of(&stack.item) {
            add(ui("info"), GRAY);
            if g.removal {
                add(format!("• {}", ui("removal")), g.color);
            } else if !g.random.is_empty() {
                add(format!("• {}", ui("random")), g.color);
            } else {
                for class in CLASS_ORDER {
                    let (Some(line), Some(name)) = (
                        g.by_class.get(class),
                        d.classes.get(class),
                    ) else { continue };
                    add(
                        format!("• {}: {}", name[l], line.text[l]),
                        if line.fx.is_some() { g.color } else { DARK },
                    );
                }
            }
            return;
        }
        if let Some(j) = jewel(&stack.item) {
            let slot = match j.kind {
                JKind::Ring => tr_l(l, "Кольцо", "Ring"),
                JKind::Necklace => tr_l(l, "Ожерелье", "Necklace"),
                JKind::Quiver => tr_l(l, "Колчан", "Quiver"),
            };
            add(
                format!(
                    "{slot}: {}", tr_l(l,
                    "надеть во вкладке «Бижутерия» (J)",
                    "put on in the Jewelry tab (J)")
                ),
                GRAY,
            );
            for f in jewel_fx(&stack.item) {
                let text = crafted_line(f, l);
                if !text.is_empty() {
                    add(format!(" {text}"), 0x55FF55);
                }
            }
            if j.kind == JKind::Quiver {
                let (_, n) = quiver_arrows(stack);
                add(
                    format!(
                        "{} {}/{}", tr_l(l, "Стрелы:", "Arrows:"), n,
                        quiver_cap(stack)
                    ),
                    GRAY,
                );
            }
        }
        if let Some(list) = crafted_fx(stack) {
            add(
                tr_l(l, "Создано мастером:", "Made by a master:"),
                0xC8A86A,
            );
            for f in list.iter() {
                let text = crafted_line(f, l);
                if !text.is_empty() {
                    add(format!(" {text}"), 0x9CB4FF);
                }
            }
        } else if let Some(c) = our_tag(stack) {
            if &*stack.item == "minecraft:potion" {
                add(
                    tr_l(
                        l,
                        "Сварено алхимиком: дольше и сильнее",
                        "Brewed by an alchemist: longer and stronger",
                    ),
                    0xC8A86A,
                );
            } else if c.contains_key(&JavaString::from("sat")) {
                add(
                    tr_l(
                        l,
                        "Приготовлено поваром: сытнее",
                        "Made by a cook: more filling",
                    ),
                    0xC8A86A,
                );
            }
        }
        let Some(class) = gem_class(&stack.item) else { return };
        let (cap, list) = read_sockets(stack);
        let cap = cap.unwrap_or(0).max(base_sockets(&stack.item)).max(list.len() as u32);
        add(format!("{} {}/{}:", ui("sockets"), list.len(), cap), GRAY);
        for s in &list {
            let Some(g) = gem(&s.id) else { continue };
            let line = socket_line(s, class);
            let text = line.map(|x| x.text[l].clone()).unwrap_or_default();
            let boost = if s.pow > 1.001 {
                format!(" (+{}%)", ((s.pow - 1.0) * 100.0).round())
            } else {
                String::new()
            };
            let color = if line.is_some_and(|x| x.fx.is_some()) {
                g.color
            } else {
                DARK
            };
            add(format!(" ◆ {}: {}{}", g.name[l], text, boost), color);
        }
        for _ in list.len() as u32..cap {
            add(format!(" ◇ {}", ui("socket")), DARK);
        }
    }
    const JW_NS: &str = "kotost_jewelry";
    const CH_JEWEL: &str = "kotost_skilltree:jewel";
    const CH_JACT: &str = "kotost_skilltree:jact";
    /// Three rings (the third opened by a skill), a necklace, a quiver.
    const JW_SLOTS: usize = 5;
    const JW_NECKLACE: usize = 3;
    const JW_QUIVER: usize = 4;
    /// A quiver's arrows: `minecraft:custom_data` {kotost_quiver: {arrow: "minecraft:arrow", n: Int}}.
    const QUIVER_TAG: &str = "kotost_quiver";
    #[derive(Clone, Copy, PartialEq)]
    enum JKind {
        Ring,
        Necklace,
        Quiver,
    }
    struct Jewel {
        id: &'static str,
        kind: JKind,
        name: [&'static str; 2],
        /// Its own bonus while worn (the original's, from its item classes).
        fx: &'static str,
        /// A quiver's arrows (the original's).
        cap: u32,
    }
    const JEWELS: [Jewel; 19] = [
        Jewel {
            id: "copper_ring",
            kind: JKind::Ring,
            name: ["Медное кольцо", "Copper Ring"],
            fx: r#"[{"t":"blocking","v":1}]"#,
            cap: 0,
        },
        Jewel {
            id: "iron_ring",
            kind: JKind::Ring,
            name: ["Железное кольцо", "Iron Ring"],
            fx: r#"[{"t":"attr","a":"minecraft:armor","v":1,"op":0}]"#,
            cap: 0,
        },
        Jewel {
            id: "golden_ring",
            kind: JKind::Ring,
            name: ["Золотое кольцо", "Golden Ring"],
            fx: r#"[{"t":"evasion","v":1}]"#,
            cap: 0,
        },
        Jewel {
            id: "simple_necklace",
            kind: JKind::Necklace,
            name: ["Ожерелье простоты", "Simple Necklace"],
            fx: r#"[]"#,
            cap: 0,
        },
        Jewel {
            id: "arsonist_necklace",
            kind: JKind::Necklace,
            name: ["Ожерелье поджигателя", "Arsonist's Necklace"],
            fx: r#"[{"t":"dmg","v":0.05,"op":1,"tc":"burn"}]"#,
            cap: 0,
        },
        Jewel {
            id: "assassin_necklace",
            kind: JKind::Necklace,
            name: ["Ожерелье убийцы", "Assassin's Necklace"],
            fx: r#"[{"t":"crit","v":0.05},{"t":"critdmg","v":0.05}]"#,
            cap: 0,
        },
        Jewel {
            id: "fisherman_necklace",
            kind: JKind::Necklace,
            name: ["Ожерелье рыбака", "Fisherman's Necklace"],
            fx: r#"[{"t":"lootdup","v":0.05,"x":1,"e":"fishing"}]"#,
            cap: 0,
        },
        Jewel {
            id: "healer_necklace",
            kind: JKind::Necklace,
            name: ["Ожерелье целителя", "Healer's Necklace"],
            fx: r#"[{"t":"inheal","v":0.05}]"#,
            cap: 0,
        },
        Jewel {
            id: "scholar_necklace",
            kind: JKind::Necklace,
            name: ["Ожерелье учёного", "Scholar's Necklace"],
            fx: r#"[{"t":"exp_per_minute","v":1}]"#,
            cap: 0,
        },
        Jewel {
            id: "traveler_necklace",
            kind: JKind::Necklace,
            name: [
                "Ожерелье путешественника",
                "Traveler's Necklace",
            ],
            fx: r#"[{"t":"attr","a":"minecraft:movement_speed","v":0.05,"op":1}]"#,
            cap: 0,
        },
        Jewel {
            id: "quiver",
            kind: JKind::Quiver,
            name: ["Колчан", "Quiver"],
            fx: r#"[]"#,
            cap: 250,
        },
        Jewel {
            id: "armored_quiver",
            kind: JKind::Quiver,
            name: ["Бронированный колчан", "Armored Quiver"],
            fx: r#"[{"t":"attr","a":"minecraft:armor","v":2,"op":0}]"#,
            cap: 150,
        },
        Jewel {
            id: "bone_quiver",
            kind: JKind::Quiver,
            name: ["Костяной колчан", "Bone Quiver"],
            fx: r#"[{"t":"lootdup","v":0.05,"x":1,"e":"mobs"}]"#,
            cap: 150,
        },
        Jewel {
            id: "diamond_quiver",
            kind: JKind::Quiver,
            name: ["Алмазный колчан", "Diamond Quiver"],
            fx: r#"[{"t":"crit","v":0.05}]"#,
            cap: 150,
        },
        Jewel {
            id: "fiery_quiver",
            kind: JKind::Quiver,
            name: ["Огненный колчан", "Fiery Quiver"],
            fx: r#"[{"t":"dmg","v":0.05,"op":1,"tc":"burn"}]"#,
            cap: 150,
        },
        Jewel {
            id: "gilded_quiver",
            kind: JKind::Quiver,
            name: ["Позолоченный колчан", "Gilded Quiver"],
            fx: r#"[{"t":"attr","a":"minecraft:movement_speed","v":0.05,"op":1}]"#,
            cap: 150,
        },
        Jewel {
            id: "healing_quiver",
            kind: JKind::Quiver,
            name: ["Исцеляющий колчан", "Healing Quiver"],
            fx: r#"[{"t":"inheal","v":0.05}]"#,
            cap: 150,
        },
        Jewel {
            id: "silent_quiver",
            kind: JKind::Quiver,
            name: ["Бесшумный колчан", "Silent Quiver"],
            fx: r#"[{"t":"stealth","v":5}]"#,
            cap: 150,
        },
        Jewel {
            id: "toxic_quiver",
            kind: JKind::Quiver,
            name: ["Токсичный колчан", "Toxic Quiver"],
            fx: r#"[{"t":"dmg","v":0.05,"op":1,"tc":"poison"}]"#,
            cap: 150,
        },
    ];
    fn jewel(item: &str) -> Option<&'static Jewel> {
        let id = item.strip_prefix(JW_NS).or_else(|| item.strip_prefix(MOD))?.strip_prefix(':')?;
        JEWELS.iter().find(|j| j.id == id)
    }
    fn jewel_kind(item: &str) -> Option<JKind> {
        jewel(item).map(|j| j.kind)
    }
    /// A piece's own bonus, parsed once.
    fn jewel_fx(item: &str) -> &'static [Fx] {
        static FX: OnceLock<HashMap<&'static str, Vec<Fx>>> = OnceLock::new();
        let map = FX
            .get_or_init(|| {
                JEWELS
                    .iter()
                    .map(|j| {
                        let v: serde_json::Value = serde_json::from_str(j.fx)
                            .unwrap_or(serde_json::Value::Null);
                        (
                            j.id,
                            v
                                .as_array()
                                .map(|a| a.iter().filter_map(parse_fx).collect())
                                .unwrap_or_default(),
                        )
                    })
                    .collect()
            });
        jewel(item).and_then(|j| map.get(j.id)).map_or(&[], |v| v.as_slice())
    }
    fn is_arrow(item: &str) -> bool {
        matches!(item, "minecraft:arrow" | "minecraft:spectral_arrow")
    }
    /// A plain stack: no name, potion, enchantment... (only these go into a quiver).
    fn plain(st: &ItemStack) -> bool {
        st.data().is_none_or(|d| d.is_empty())
    }
    /// The arrows in a quiver: their item and how many.
    fn quiver_arrows(st: &ItemStack) -> (String, u32) {
        let key = |k: &str| JavaString::from(k);
        let Some(Tag::Compound(c)) = st
            .custom_data()
            .and_then(|d| d.get(&key(QUIVER_TAG))) else {
            return (String::new(), 0);
        };
        let arrow = match c.get(&key("arrow")) {
            Some(Tag::String(s)) => s.to_string_lossy(),
            _ => String::new(),
        };
        let n = c.get(&key("n")).and_then(tag_num).unwrap_or(0.0).max(0.0) as u32;
        if arrow.is_empty() { (arrow, 0) } else { (arrow, n) }
    }
    fn set_quiver_arrows(st: &mut ItemStack, arrow: &str, n: u32) {
        let key = |k: &str| JavaString::from(k);
        let mut data: Compound = st.custom_data().cloned().unwrap_or_default();
        if n == 0 {
            data.remove(&key(QUIVER_TAG));
        } else {
            data.insert(
                key(QUIVER_TAG),
                Tag::Compound(
                    Compound::from([
                        (key("arrow"), Tag::String(key(arrow))),
                        (key("n"), Tag::Int(n as i32)),
                    ]),
                ),
            );
        }
        let tag = if data.is_empty() { None } else { Some(Tag::Compound(data)) };
        st.data_mut().set_other("minecraft:custom_data", tag);
        st.tidy();
    }
    /// How many arrows a quiver holds: its own, and its maker's "Crafted Quivers: +N Capacity".
    fn quiver_cap(st: &ItemStack) -> u32 {
        let own = jewel(&st.item).map_or(0, |j| j.cap) as f64;
        let more: f64 = crafted_fx(st)
            .map_or(
                0.0,
                |l| l.iter().filter(|f| f.kind == Kind::QCap).map(|f| f.v).sum(),
            );
        (own + more).max(0.0) as u32
    }
    /// Ring slots: two, and the tree's "+1 Ring Slots".
    fn ring_slots(learned: &[u16]) -> usize {
        (2.0 + learned_sum(learned, Kind::RSlot, None).round()).clamp(2.0, 3.0) as usize
    }
    /// A stack as one line of text (SNBT, hex: names and lore may hold anything).
    fn stack_line(st: &ItemStack) -> String {
        let k = |s: &str| JavaString::from(s);
        let mut c = Compound::from([
            (k("id"), Tag::String(k(&st.item))),
            (k("count"), Tag::Int(st.count as i32)),
        ]);
        if let Some(t) = horizon_client::item_data::encode_components(st) {
            c.insert(k("components"), t);
        }
        horizon_world::snbt_text::to_snbt(&Tag::Compound(c))
    }
    fn line_stack(s: &str) -> Option<ItemStack> {
        let (tag, _) = horizon_core::nbt::parse_snbt(s).ok()?;
        let Tag::Compound(c) = tag else { return None };
        ItemStack::from_nbt(&c).filter(|st| st.count > 0)
    }
    fn hex(s: &str) -> String {
        s.bytes().map(|b| format!("{b:02x}")).collect()
    }
    fn unhex(s: &str) -> Option<String> {
        let b: Option<Vec<u8>> = (0..s.len() / 2)
            .map(|i| u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok())
            .collect();
        String::from_utf8(b?).ok()
    }
    struct JStore {
        loaded: bool,
        dir: Option<std::path::PathBuf>,
        worn: HashMap<u128, Vec<Option<ItemStack>>>,
        dirty: bool,
    }
    enum JAsk {
        /// Inventory slot k (its item's id, to be sure it is still the one clicked): put it on / into the quiver.
        Use(u128, usize, String),
        /// Take off worn slot j.
        Off(u128, usize),
        State(u128),
    }
    static JSTORE: Mutex<Option<JStore>> = Mutex::new(None);
    static JASKS: Mutex<Vec<JAsk>> = Mutex::new(Vec::new());
    static JSHOTS: Mutex<Vec<u128>> = Mutex::new(Vec::new());
    static JPICKS: Mutex<Vec<(u128, String)>> = Mutex::new(Vec::new());
    /// Who was given a quiver's arrow for their bow, and when: their next shot takes it from the quiver.
    static PENDING: Mutex<Option<HashMap<u128, u64>>> = Mutex::new(None);
    fn jewel_file(dir: &std::path::Path) -> std::path::PathBuf {
        dir.join("kotost_skilltree").join("jewelry.txt")
    }
    fn jewel_load(dir: &std::path::Path) -> HashMap<u128, Vec<Option<ItemStack>>> {
        let mut out: HashMap<u128, Vec<Option<ItemStack>>> = HashMap::new();
        let text = std::fs::read_to_string(jewel_file(dir)).unwrap_or_default();
        for line in text.lines() {
            let mut w = line.split('\t');
            let (Some(u), Some(slot), Some(item)) = (w.next(), w.next(), w.next()) else {
                continue
            };
            let (Ok(u), Ok(slot)) = (u128::from_str_radix(u, 16), slot.parse::<usize>())
            else { continue };
            let Some(st) = unhex(item).as_deref().and_then(line_stack) else { continue };
            if slot < JW_SLOTS {
                out.entry(u).or_insert_with(|| vec![None; JW_SLOTS])[slot] = Some(st);
            }
        }
        out
    }
    fn jewel_save(st: &mut JStore) {
        let Some(dir) = st.dir.clone() else { return };
        let mut out = String::new();
        for (u, slots) in &st.worn {
            for (i, s) in slots.iter().enumerate() {
                if let Some(s) = s {
                    out.push_str(&format!("{u:032x}\t{i}\t{}\n", hex(& stack_line(s))));
                }
            }
        }
        let path = jewel_file(&dir);
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(&dir));
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, out).is_ok() && std::fs::rename(&tmp, &path).is_ok() {
            st.dirty = false;
        }
    }
    /// What a player wears that gives its bonus now (a ring in a slot the tree no longer opens doesn't).
    fn jewels_of(uuid: u128, learned: &[u16]) -> Vec<ItemStack> {
        let rs = ring_slots(learned);
        let guard = lock(&JSTORE);
        let Some(w) = guard.as_ref().and_then(|s| s.worn.get(&uuid)) else {
            return Vec::new()
        };
        w.iter()
            .enumerate()
            .filter(|(i, _)| *i >= 3 || *i < rs)
            .filter_map(|(_, s)| s.clone())
            .collect()
    }
    pub fn jewel_ask(player: u128, data: &[u8]) {
        let ask = match data {
            [0, k, id @ ..] => {
                JAsk::Use(player, *k as usize, String::from_utf8_lossy(id).into_owned())
            }
            [1, j, ..] => JAsk::Off(player, *j as usize),
            _ => JAsk::State(player),
        };
        let mut asks = lock(&JASKS);
        if asks.len() < 256 {
            asks.push(ask);
        }
    }
    /// `native_entity_shoot_bow` (server).
    pub fn shoot_bow(player: u128) {
        // Reserve once when the bow shoots or the crossbow loads, even with Multishot.
        if with(&PENDING, |m| m.remove(&player)).is_some() {
            lock(&JSHOTS).push(player);
        }
    }
    /// `native_player_pickup_arrow` (server).
    pub fn pickup_arrow(player: u128, item: &str) {
        if is_arrow(item) {
            let mut l = lock(&JPICKS);
            if l.len() < 256 {
                l.push((player, item.to_owned()));
            }
        }
    }
    /// `native_living_get_projectile` (both sides): no arrows in the inventory, arrows in the worn quiver.
    pub fn get_projectile(
        game: &Game<'_>,
        player: Option<u128>,
        weapon: &ItemStack,
        projectile: &mut Option<ItemStack>,
    ) {
        let Some(u) = player else { return };
        if projectile.as_ref().is_some_and(|p| p.count > 0) {
            with(&PENDING, |m| m.remove(&u));
            return;
        }
        if !matches!(kind_of(& weapon.item), "bow" | "crossbow") {
            return;
        }
        let on_server = lock(&JSTORE)
            .as_ref()
            .and_then(|s| s.worn.get(&u))
            .and_then(|w| w[JW_QUIVER].clone());
        let quiver = on_server
            .or_else(|| {
                if game.native_window() {
                    lock(&CLIENT).as_ref().and_then(|c| c.worn[JW_QUIVER].clone())
                } else {
                    None
                }
            });
        let Some(q) = quiver else { return };
        let (arrow, n) = quiver_arrows(&q);
        if n == 0 {
            return;
        }
        *projectile = Some(ItemStack::new(&arrow, 1));
        with(&PENDING, |m| m.insert(u, now()));
    }
    /// The jewelry's server work, each tick before the tree's (out of its lock).
    fn jewel_tick(game: &mut Game<'_>) {
        use super::native_inventories::NativeInventoryKind as Inv;
        let dir = game.world_dir();
        let asks: Vec<JAsk> = std::mem::take(&mut *lock(&JASKS));
        let shots: Vec<u128> = std::mem::take(&mut *lock(&JSHOTS));
        let picks: Vec<(u128, String)> = std::mem::take(&mut *lock(&JPICKS));
        let mut guard = lock(&JSTORE);
        let st = guard
            .get_or_insert_with(|| JStore {
                loaded: false,
                dir: None,
                worn: HashMap::new(),
                dirty: false,
            });
        if !st.loaded || st.dir != dir {
            if st.dirty {
                jewel_save(st);
            }
            st.worn = dir.as_deref().map(jewel_load).unwrap_or_default();
            st.dir = dir;
            st.loaded = true;
        }
        if st.dir.is_none() || (asks.is_empty() && shots.is_empty() && picks.is_empty())
        {
            return;
        }
        let mut tell: HashSet<u128> = HashSet::new();
        let mut notes: Vec<(u128, &str, &str)> = Vec::new();
        for ask in asks {
            match ask {
                JAsk::State(u) => {
                    tell.insert(u);
                }
                JAsk::Off(u, j) => {
                    tell.insert(u);
                    let Some(stack) = st
                        .worn
                        .get(&u)
                        .and_then(|w| w.get(j).cloned().flatten()) else { continue };
                    match game.classic_give_stack(u, stack) {
                        None => {
                            st.worn.get_mut(&u).expect("worn")[j] = None;
                            st.dirty = true;
                        }
                        Some(_) => {
                            notes
                                .push((
                                    u,
                                    "Нет места в инвентаре",
                                    "No room in the inventory",
                                ))
                        }
                    }
                }
                JAsk::Use(u, k, id) => {
                    tell.insert(u);
                    let Ok(inv) = game.native_inventory(u, Inv::Player) else {
                        continue
                    };
                    let Some(Some(item)) = inv.slots.get(k).cloned().filter(|_| k < 36)
                    else { continue };
                    if *item.item != *id {
                        continue;
                    }
                    let rs = ring_slots(&learned_of(u));
                    let worn = st.worn.entry(u).or_insert_with(|| vec![None; JW_SLOTS]);
                    if is_arrow(&item.item) {
                        let Some(q) = worn[JW_QUIVER].as_mut() else {
                            notes
                                .push((
                                    u,
                                    "Сначала наденьте колчан",
                                    "Put on a quiver first",
                                ));
                            continue;
                        };
                        let (arrow, n) = quiver_arrows(q);
                        let room = quiver_cap(q).saturating_sub(n);
                        if !plain(&item) {
                            notes
                                .push((
                                    u,
                                    "В колчан идут только обычные стрелы",
                                    "Only plain arrows go into a quiver",
                                ));
                        } else if n > 0 && arrow != *item.item {
                            notes
                                .push((
                                    u,
                                    "В колчане другие стрелы",
                                    "The quiver holds other arrows",
                                ));
                        } else if room == 0 {
                            notes
                                .push((u, "Колчан полон", "The quiver is full"));
                        } else {
                            let put = room.min(item.count);
                            let rest = (item.count > put)
                                .then(|| {
                                    let mut r = item.clone();
                                    r.count -= put;
                                    r
                                });
                            if game
                                .native_set_inventory_slot(
                                    u,
                                    Inv::Player,
                                    k,
                                    Some(&item),
                                    rest,
                                )
                                .is_ok()
                            {
                                set_quiver_arrows(q, &item.item, n + put);
                                st.dirty = true;
                            }
                        }
                        continue;
                    }
                    let Some(kind) = jewel_kind(&item.item) else {
                        notes
                            .push((
                                u,
                                "Это не бижутерия",
                                "That is not jewelry",
                            ));
                        continue;
                    };
                    let target = match kind {
                        JKind::Ring => (0..rs).find(|&i| worn[i].is_none()).unwrap_or(0),
                        JKind::Necklace => JW_NECKLACE,
                        JKind::Quiver => JW_QUIVER,
                    };
                    let old = worn[target].clone();
                    if game
                        .native_set_inventory_slot(u, Inv::Player, k, Some(&item), old)
                        .is_ok()
                    {
                        worn[target] = Some(item);
                        st.dirty = true;
                    }
                }
            }
        }
        for u in shots {
            if let Some(q) = st.worn.get_mut(&u).and_then(|w| w[JW_QUIVER].as_mut()) {
                let (arrow, n) = quiver_arrows(q);
                if n > 0 {
                    set_quiver_arrows(q, &arrow, n - 1);
                    st.dirty = true;
                    tell.insert(u);
                }
            }
        }
        for (u, item) in picks {
            let Some(q) = st.worn.get_mut(&u).and_then(|w| w[JW_QUIVER].as_mut()) else {
                continue
            };
            let (arrow, n) = quiver_arrows(q);
            if (n > 0 && arrow != item) || n >= quiver_cap(q) {
                continue;
            }
            let Ok(inv) = game.native_inventory(u, Inv::Player) else { continue };
            let Some((k, s)) = inv
                .slots
                .iter()
                .take(36)
                .enumerate()
                .filter_map(|(k, s)| s.as_ref().map(|s| (k, s.clone())))
                .find(|(_, s)| *s.item == *item && plain(s)) else {
                continue;
            };
            let rest = (s.count > 1)
                .then(|| {
                    let mut r = s.clone();
                    r.count -= 1;
                    r
                });
            if game.native_set_inventory_slot(u, Inv::Player, k, Some(&s), rest).is_ok()
            {
                set_quiver_arrows(q, &item, n + 1);
                st.dirty = true;
                tell.insert(u);
            }
        }
        if st.dirty {
            jewel_save(st);
        }
        let sends: Vec<(u128, Vec<u8>)> = tell
            .into_iter()
            .map(|u| {
                let rs = ring_slots(&learned_of(u));
                let mut out = vec![rs as u8, JW_SLOTS as u8];
                for j in 0..JW_SLOTS {
                    let line = st
                        .worn
                        .get(&u)
                        .and_then(|w| w[j].as_ref())
                        .map(stack_line)
                        .unwrap_or_default();
                    out.extend_from_slice(&(line.len() as u16).to_le_bytes());
                    out.extend_from_slice(line.as_bytes());
                }
                (u, out)
            })
            .collect();
        drop(guard);
        for (u, data) in sends {
            let _ = game.native_net_send_to_player(u, CH_JEWEL, &data);
        }
        for (u, ru, en) in notes {
            note(game, u, ru, en);
        }
    }
    const JW_W: f32 = 380.0;
    const JW_H: f32 = 206.0;
    const CELL: f32 = 22.0;
    fn jw_origin(w: f32, h: f32) -> [f32; 2] {
        [
            ((w - JW_W) / 2.0).max(2.0),
            (TABS_H + ((h - BAR - TABS_H - JW_H) / 2.0).max(4.0)).floor(),
        ]
    }
    fn worn_rect(o: [f32; 2], j: usize) -> [f32; 4] {
        match j {
            0..3 => [o[0] + 10.0 + j as f32 * 26.0, o[1] + 22.0, CELL, CELL],
            JW_NECKLACE => [o[0] + 10.0, o[1] + 66.0, CELL, CELL],
            _ => [o[0] + 10.0, o[1] + 110.0, CELL, CELL],
        }
    }
    /// Inventory slot k (0..9 the hotbar, 9..36 the rest) in the grid: the rest on top, the hotbar below.
    fn inv_rect(o: [f32; 2], k: usize) -> [f32; 4] {
        let (row, col) = if k < 9 { (3, k) } else { ((k - 9) / 9, (k - 9) % 9) };
        let gap = if row == 3 { 4.0 } else { 0.0 };
        [
            o[0] + 150.0 + col as f32 * 24.0,
            o[1] + 22.0 + row as f32 * 24.0 + gap,
            CELL,
            CELL,
        ]
    }
    fn jewel_name(st: &ItemStack, l: usize) -> String {
        match jewel(&st.item) {
            Some(j) => j.name[l].to_owned(),
            None => kind_of(&st.item).replace('_', " "),
        }
    }
    /// What the worn jewelry gives, as the tooltip's lines (own bonus, gems, maker's, the tree's per gem).
    fn jewel_summary(c: &Client, l: usize) -> Vec<String> {
        let mut fxs: Vec<Fx> = Vec::new();
        let mut gems = 0usize;
        for (j, s) in c.worn.iter().enumerate() {
            let Some(s) = s else { continue };
            if j < 3 && j >= c.ring_slots {
                continue;
            }
            fxs.extend(jewel_fx(&s.item).iter().cloned());
            if gem_class(&s.item).is_some() {
                for g in read_sockets(s).1 {
                    gems += 1;
                    if let Some(fx) = socket_line(&g, "jewelry")
                        .and_then(|x| x.fx.as_ref())
                    {
                        let mut f = fx.clone();
                        f.v *= g.pow as f64;
                        fxs.push(f);
                    }
                }
            }
            if let Some(list) = crafted_fx(s) {
                fxs.extend(list.iter().filter(|f| f.kind != Kind::QCap).cloned());
            }
        }
        let t = tree();
        for (i, on) in c.learned.iter().enumerate() {
            if !on {
                continue;
            }
            for fx in &t.skills[i].fx {
                if fx.per_gem.as_deref() == Some("jewelry") && gems > 0 {
                    let mut f = fx.clone();
                    f.v *= gems as f64;
                    f.per_gem = None;
                    fxs.push(f);
                }
            }
        }
        let refs: Vec<&Fx> = fxs.iter().collect();
        merged(&refs)
            .iter()
            .map(|f| crafted_line(f, l))
            .filter(|s| !s.is_empty())
            .collect()
    }
    /// A worn or carried piece's lines in the info box.
    fn jewel_info(st: &ItemStack, l: usize) -> Vec<(String, u32)> {
        let mut rows = vec![(jewel_name(st, l), 0xFFFFFF)];
        let mut parts: Vec<String> = jewel_fx(&st.item)
            .iter()
            .map(|f| crafted_line(f, l))
            .filter(|s| !s.is_empty())
            .collect();
        if gem_class(&st.item).is_some() {
            let (cap, list) = read_sockets(st);
            let cap = cap
                .unwrap_or(0)
                .max(base_sockets(&st.item))
                .max(list.len() as u32);
            let names: Vec<String> = list
                .iter()
                .filter_map(|g| gem(&g.id))
                .map(|g| g.name[l].clone())
                .collect();
            let head = format!(
                "{} {}/{}", tr_l(l, "Гнёзда", "Sockets"), list.len(), cap
            );
            parts
                .push(
                    if names.is_empty() {
                        head
                    } else {
                        format!("{head}: {}", names.join(", "))
                    },
                );
        }
        if jewel_kind(&st.item) == Some(JKind::Quiver) {
            let (_, n) = quiver_arrows(st);
            parts
                .push(
                    format!(
                        "{} {}/{}", tr_l(l, "Стрелы", "Arrows"), n, quiver_cap(st)
                    ),
                );
        }
        if let Some(list) = crafted_fx(st) {
            let made: Vec<String> = list
                .iter()
                .map(|f| crafted_line(f, l))
                .filter(|s| !s.is_empty())
                .collect();
            if !made.is_empty() {
                parts
                    .push(
                        format!(
                            "{} {}", tr_l(l, "мастер:", "master:"), made.join(", ")
                        ),
                    );
            }
        }
        if parts.is_empty() && is_arrow(&st.item) {
            parts
                .push(
                    tr_l(
                        l,
                        "Клик — в надетый колчан",
                        "Click: into the worn quiver",
                    ),
                );
        }
        rows.push((parts.join(" · "), 0xC8C0D8));
        rows
    }
    fn slot_box(
        game: &Game<'_>,
        b: &mut HudBatch,
        r: [f32; 4],
        hot: bool,
        locked: bool,
    ) {
        game.native_fill(
            b,
            r,
            if locked { 0xFF16121E } else if hot { 0xFF4A3A6A } else { 0xFF2A2238 },
        );
        let edge = if locked { 0xFF2A2438 } else { 0xFF5A4A7A };
        game.native_fill(b, [r[0], r[1], r[2], 1.0], edge);
        game.native_fill(b, [r[0], r[1] + r[3] - 1.0, r[2], 1.0], edge);
        game.native_fill(b, [r[0], r[1], 1.0, r[3]], edge);
        game.native_fill(b, [r[0] + r[2] - 1.0, r[1], 1.0, r[3]], edge);
    }
    fn render_jewelry(game: &Game<'_>, b: &mut HudBatch, c: &Client, m: [f32; 2]) {
        let (w, h) = (b.width, b.height);
        let l = lang();
        let o = jw_origin(w, h);
        game.native_fill(b, [o[0], o[1], JW_W, JW_H], 0xE0140E1E);
        game.native_fill(b, [o[0], o[1], JW_W, 1.0], 0xFF3A2A5A);
        let mut hover: Option<ItemStack> = None;
        game.classic_text(
            b,
            tr("Кольца", "Rings"),
            [o[0] + 10.0, o[1] + 10.0],
            0xE8D8A8,
            true,
        );
        game.classic_text(
            b,
            tr("Ожерелье", "Necklace"),
            [o[0] + 10.0, o[1] + 54.0],
            0xE8D8A8,
            true,
        );
        game.classic_text(
            b,
            tr("Колчан", "Quiver"),
            [o[0] + 10.0, o[1] + 98.0],
            0xE8D8A8,
            true,
        );
        for j in 0..JW_SLOTS {
            let r = worn_rect(o, j);
            let locked = j < 3 && j >= c.ring_slots;
            let hot = inside(m, r);
            slot_box(game, b, r, hot, locked);
            if let Some(st) = &c.worn[j] {
                let _ = game.native_item_stack(b, st, [r[0] + 3.0, r[1] + 3.0], 16.0);
                if hot {
                    hover = Some(st.clone());
                }
            }
        }
        if c.ring_slots < 3 {
            game.classic_text(
                b,
                tr("3-й — «Аристократ»", "3rd: Aristocrat"),
                [o[0] + 10.0, o[1] + 46.0 - 2.0],
                0x7A7090,
                true,
            );
        }
        if let Some(q) = &c.worn[JW_QUIVER] {
            let (_, n) = quiver_arrows(q);
            let cap = quiver_cap(q).max(1);
            let bar = [o[0] + 38.0, o[1] + 118.0, 100.0, 3.0];
            game.native_fill(b, bar, 0xFF2A2436);
            game.native_fill(
                b,
                [bar[0], bar[1], bar[2] * (n as f32 / cap as f32).min(1.0), bar[3]],
                0xFF5A9AE8,
            );
            let s = format!("{} {} / {}", tr("Стрелы", "Arrows"), n, cap);
            game.classic_text(b, &s, [o[0] + 38.0, o[1] + 106.0], 0xD0C8E0, true);
        }
        game.classic_text(
            b,
            tr(
                "Инвентарь: клик надевает, клик по слоту снимает",
                "Inventory: click to put on, click a slot to take off",
            ),
            [o[0] + 150.0, o[1] + 10.0],
            0xB0A8C8,
            true,
        );
        for k in 0..36 {
            let r = inv_rect(o, k);
            let hot = inside(m, r);
            slot_box(game, b, r, hot, false);
            if let Some(Some(st)) = game.inventory.get(k) {
                if st.count == 0 {
                    continue;
                }
                let _ = game.native_item_stack(b, st, [r[0] + 3.0, r[1] + 3.0], 16.0);
                let usable = jewel_kind(&st.item).is_some()
                    || (is_arrow(&st.item) && c.worn[JW_QUIVER].is_some());
                if !usable {
                    game.native_fill(b, r, 0x90100818);
                }
                if hot {
                    hover = Some(st.clone());
                }
            }
        }
        let ib = [o[0] + 150.0, o[1] + 126.0, 214.0, 40.0];
        game.native_fill(b, ib, 0xC0201830);
        if let Some(st) = &hover {
            let mut y = ib[1] + 4.0;
            for (text, colour) in jewel_info(st, l) {
                for line in wrap(game, &text, ib[2] - 8.0).into_iter().take(2) {
                    game.classic_text(b, &line, [ib[0] + 4.0, y], colour, true);
                    y += 10.0;
                }
            }
        }
        game.native_fill(b, [o[0] + 8.0, o[1] + 172.0, JW_W - 16.0, 1.0], 0xFF3A2A5A);
        let sum = jewel_summary(c, l);
        let text = if sum.is_empty() {
            tr(
                    "Бижутерия пока ничего не даёт",
                    "Your jewelry gives nothing yet",
                )
                .to_owned()
        } else {
            format!("{} {}", tr("Сейчас:", "Now:"), sum.join(" · "))
        };
        let mut y = o[1] + 178.0;
        for line in wrap(game, &text, JW_W - 20.0).into_iter().take(3) {
            game.classic_text(b, &line, [o[0] + 10.0, y], 0x9CE89C, true);
            y += 10.0;
        }
    }
    /// A click on the tab: a worn slot takes off, an inventory item puts on.
    fn jewelry_click(game: &Game<'_>, c: &mut Client, w: f32, h: f32, m: [f32; 2]) {
        let o = jw_origin(w, h);
        for j in 0..JW_SLOTS {
            if inside(m, worn_rect(o, j)) {
                if c.worn[j].is_some() {
                    c.out.push((CH_JACT, vec![1, j as u8]));
                }
                return;
            }
        }
        for k in 0..36 {
            if inside(m, inv_rect(o, k)) {
                if let Some(Some(st)) = game.inventory.get(k) {
                    if st.count > 0 {
                        let mut d = vec![0, k as u8];
                        d.extend_from_slice(st.item.as_bytes());
                        c.out.push((CH_JACT, d));
                    }
                }
                return;
            }
        }
    }
    /// The server's word on what this player wears.
    fn jewel_state(c: &mut Client, data: &[u8]) {
        if data.len() < 2 {
            return;
        }
        c.ring_slots = (data[0] as usize).clamp(2, 3);
        let n = (data[1] as usize).min(JW_SLOTS);
        let mut at = 2;
        for j in 0..n {
            let Some(len) = data
                .get(at..at + 2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]) as usize) else { return };
            at += 2;
            let text = data
                .get(at..at + len)
                .map(|b| String::from_utf8_lossy(b).into_owned())
                .unwrap_or_default();
            at += len;
            c.worn[j] = if text.is_empty() { None } else { line_stack(&text) };
        }
    }
