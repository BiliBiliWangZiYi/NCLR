//! Every SkyBlock item and recipe, read once from the two tables in `assets/hql`.

use std::collections::HashMap;

static ITEMS: &str = include_str!("../assets/hql/items.tsv");
static RECIPES: &str = include_str!("../assets/hql/recipes.tsv");
/// What prices name but the item table lacks.
const COIN: &str = "SKYBLOCK_COIN\ti\t§6Coins\t\t{id:\"minecraft:gold_nugget\"}";
/// Between the lines of a lore.
pub const LINE: char = '\u{1f}';

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Goods,
    Pet,
    Book,
    /// A mob, a boss or a shopkeeper.
    Being,
}

pub struct Goods {
    pub id: &'static str,
    pub kind: Kind,
    pub name: &'static str,
    pub lore: &'static str,
    pub snbt: &'static str,
    /// A player's head, whose skin the game has to load.
    pub head: bool,
    /// The name and the lore as they are searched: plain and in lower case.
    plain: String,
    plain_lore: String,
    low_id: String,
    /// Its name and its id shortened to their first letters: "aots" is from an id.
    short: [String; 2],
}

/// Some of an item, one the table may not have.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub item: Option<u32>,
    pub id: &'static str,
    pub count: f64,
    /// The chance of a drop, or "".
    pub chance: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Way {
    Craft,
    Forge,
    Shop,
    Trade,
    Kat,
    Drop,
}

pub struct Crafting {
    pub way: Way,
    pub made: Part,
    /// A crafting grid's nine cells, else what it costs.
    pub parts: Vec<Option<Part>>,
    /// Who sells or drops it.
    pub owner: Option<Part>,
    pub note: &'static str,
    pub seconds: f64,
}

pub struct Data {
    pub items: Vec<Goods>,
    pub recipes: Vec<Crafting>,
    /// The items the list shows, in its order.
    pub order: Vec<u32>,
    ids: HashMap<&'static str, u32>,
    /// Items by plain name, `None` for a name several have.
    names: HashMap<String, Option<u32>>,
    /// The enchanted books by what they give: "sharpness vi".
    books: HashMap<String, u32>,
    made: Vec<Vec<u32>>,
    used: Vec<Vec<u32>>,
}

/// `text` without its `§` codes.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

/// `NAME;10` as its name and 10, to come after `NAME;9`.
fn natural(id: &str) -> (&str, u32) {
    match id.rsplit_once([';', '-']) {
        Some((base, n)) => n.parse().map_or((id, 0), |n| (base, n)),
        None => (id, 0),
    }
}

impl Data {
    pub fn load() -> Self {
        let items: Vec<Goods> = ITEMS.lines().chain([COIN]).filter_map(item).collect();
        let ids: HashMap<_, _> = (0..).zip(&items).map(|(i, item)| (item.id, i)).collect();
        let mut names = HashMap::new();
        for (i, item) in (0..).zip(&items) {
            names.entry(item.plain.clone()).and_modify(|known| *known = None).or_insert(Some(i));
        }
        let books = (0..).zip(&items).filter(|(_, item)| item.kind == Kind::Book).filter_map(|(i, item)| Some((item.gives()?.trim().to_lowercase(), i))).collect();
        let mut order: Vec<u32> = (0..items.len() as u32 - 1).collect();
        order.sort_by_key(|&i| {
            let item = &items[i as usize];
            (item.kind, natural(item.id))
        });
        let mut data = Self {
            made: vec![Vec::new(); items.len()],
            used: vec![Vec::new(); items.len()],
            recipes: Vec::new(),
            items,
            order,
            ids,
            names,
            books,
        };
        for line in RECIPES.lines() {
            let Some(recipe) = data.recipe(line) else { continue };
            let n = data.recipes.len() as u32;
            let owner = recipe.owner.and_then(|p| p.item);
            let mut add = |list: fn(&mut Self) -> &mut Vec<Vec<u32>>, item: Option<u32>| {
                let Some(item) = item else { return };
                let of = &mut list(&mut data)[item as usize];
                // An ingredient in several cells is one use.
                if of.last() != Some(&n) {
                    of.push(n);
                }
            };
            add(|d| &mut d.made, recipe.made.item);
            add(|d| &mut d.made, owner);
            add(|d| &mut d.used, owner);
            for part in recipe.parts.iter().flatten().filter(|p| p.id != "SKYBLOCK_COIN") {
                add(|d| &mut d.used, part.item);
            }
            data.recipes.push(recipe);
        }
        data
    }

    fn part(&self, text: &'static str) -> Option<Part> {
        if text.is_empty() {
            return None;
        }
        let split = text.rsplit_once(':').and_then(|(id, n)| Some((id, n.parse().ok()?)));
        let (id, count) = split.unwrap_or((text, 1.0));
        Some(Part { item: self.find(id), id, count, chance: "" })
    }

    fn recipe(&self, line: &'static str) -> Option<Crafting> {
        let mut fields = line.split('\t');
        let way = match fields.next()? {
            "C" => Way::Craft,
            "F" => Way::Forge,
            "N" => Way::Shop,
            "T" => Way::Trade,
            "K" => Way::Kat,
            "D" => Way::Drop,
            _ => return None,
        };
        let mut made = self.part(fields.next()?)?;
        let second = fields.next()?;
        let third = fields.next().unwrap_or("");
        let parts = || second.split(',').map(|p| self.part(p)).collect::<Vec<_>>();
        let (mut note, mut seconds, mut owner) = ("", 0.0, None);
        let parts = match way {
            Way::Craft => {
                note = third;
                parts()
            }
            Way::Forge => {
                seconds = third.parse().unwrap_or(0.0);
                note = fields.next().unwrap_or("");
                parts()
            }
            Way::Kat => {
                seconds = third.parse().unwrap_or(0.0);
                parts()
            }
            Way::Shop => {
                owner = self.part(third);
                parts()
            }
            Way::Trade => parts(),
            Way::Drop => {
                owner = self.part(second);
                made.chance = third;
                Vec::new()
            }
        };
        Some(Crafting { way, made, parts, owner, note, seconds })
    }

    pub fn item(&self, i: u32) -> &Goods {
        &self.items[i as usize]
    }
    pub fn find(&self, id: &str) -> Option<u32> {
        self.ids.get(id).copied()
    }
    /// The only item of this shown name.
    pub fn named(&self, name: &str) -> Option<u32> {
        self.names.get(plain(name).trim().to_lowercase().as_str()).copied().flatten()
    }
    /// The item a menu shows by its name and lines alone: a book is told by what it gives.
    pub fn shown(&self, lines: &[String]) -> Option<u32> {
        let name = lines.first()?;
        self.named(name).or_else(|| {
            let book = |line: &String| self.books.get(plain(line).trim().to_lowercase().as_str()).copied();
            if plain(name).contains("Enchanted Book") { lines.iter().find_map(book) } else { book(name) }
        })
    }
    /// The recipes that give item `i`, or those that take it.
    pub fn ways(&self, i: u32, uses: bool) -> &[u32] {
        &(if uses { &self.used } else { &self.made })[i as usize]
    }

    /// The items `query` asks for, the closest names first. Words must all start one of the
    /// name's or be the name's first letters, or be together in the lore; `#word` looks in the lore only, `@word` in the id only, and `|` separates alternatives.
    pub fn search(&self, query: &str, kind: Option<Kind>, lore: bool) -> Vec<u32> {
        let asked = asked(query);
        let shown = self.order.iter().copied().filter(|&i| kind.is_none_or(|k| self.item(i).kind == k));
        if asked.is_empty() {
            return shown.collect();
        }
        let mut found: Vec<(u8, u32)> = shown
            .filter_map(|i| {
                let item = self.item(i);
                let words = Words { name: &item.plain, lore: &item.plain_lore, id: &item.low_id, short: &item.short };
                words.closest(&asked, lore).map(|rank| (rank, i))
            })
            .collect();
        // Stable: items as close keep the list's order.
        found.sort_by_key(|f| f.0);
        found.into_iter().map(|f| f.1).collect()
    }
}

fn item(line: &'static str) -> Option<Goods> {
    let mut fields = line.split('\t');
    let id = fields.next()?;
    let kind = match fields.next()? {
        "p" => Kind::Pet,
        "b" => Kind::Book,
        "m" => Kind::Being,
        _ => Kind::Goods,
    };
    let (name, lore, snbt) = (fields.next()?, fields.next()?, fields.next()?);
    Some(Goods {
        id,
        kind,
        name,
        lore,
        snbt,
        head: snbt.contains("minecraft:player_head"),
        plain: plain(name).trim().to_lowercase(),
        plain_lore: plain(lore).replace(LINE, " ").to_lowercase(),
        low_id: id.to_lowercase(),
        short: [initials(&plain(name)), initials(id.trim_start_matches("STARRED_"))],
    })
}

/// `text` without the level it ends with ("Sharpness V").
fn unlevelled(text: &str) -> &str {
    match text.rsplit_once(' ') {
        Some((name, level)) if level.chars().all(|c| "IVXLC".contains(c)) => name,
        _ => text,
    }
}

impl Goods {
    /// The enchantment of a book, with its level.
    fn gives(&self) -> Option<String> {
        self.lore.split(LINE).map(plain).filter(|l| !l.trim().is_empty()).nth(1)
    }
    /// What the wiki calls the page about this.
    pub fn page(&self) -> String {
        let name = plain(self.name);
        // "Yeti (Sea Creature)", "◆ Couture Rune III".
        let name = name.split(" (").next().unwrap_or_default().trim_matches(|c: char| !c.is_alphanumeric() && c != '[');
        match self.kind {
            Kind::Pet => format!("{} Pet", name.rsplit("] ").next().unwrap_or(name)),
            // Its second line of text is its enchantment.
            Kind::Book => {
                let lore = self.gives();
                unlevelled(lore.as_deref().unwrap_or(name).trim()).to_owned()
            }
            _ if self.id.contains("_RUNE;") => unlevelled(name).to_owned(),
            _ => match name.strip_suffix(" Potion") {
                Some(effect) if self.id.starts_with("POTION_") => format!("{} Potion", unlevelled(effect)),
                _ => name.to_owned(),
            },
        }
    }
    /// The official wiki's page about this; its search when no page has the name.
    pub fn wiki(&self) -> String {
        let mut url = String::from("https://hypixelskyblock.minecraft.wiki/w/Special:Search?go=Go&search=");
        for byte in self.page().bytes() {
            match byte {
                b' ' => url.push('+'),
                b if b.is_ascii_alphanumeric() => url.push(char::from(b)),
                b => url += &format!("%{b:02X}"),
            }
        }
        url
    }
    pub fn low_id(&self) -> &str {
        &self.low_id
    }
    pub fn short(&self) -> &[String] {
        &self.short
    }
    pub fn plain_name(&self) -> &str {
        &self.plain
    }
}

/// The alternatives a query asks for.
pub fn asked(query: &str) -> Vec<String> {
    let query = query.to_lowercase();
    query.split('|').map(str::trim).filter(|q| !q.is_empty()).map(str::to_owned).collect()
}
/// The first letters of the words of `text`, as players shorten names ("aotv"); empty under three.
pub fn initials(text: &str) -> String {
    let text = text.to_lowercase().replace(['\'', '’'], "");
    let words = text.split(|c: char| !c.is_alphanumeric());
    let short: String = words.filter_map(|w| w.chars().next()).filter(|c| c.is_alphabetic()).collect();
    if short.chars().count() < 3 { String::new() } else { short }
}

/// Whether a word of `text` starts with `asked`, which may go on over the next words: "eat" is
/// not in "feather". What is bound to a soul isn't about souls.
fn starts(text: &str, asked: &str) -> bool {
    text.match_indices(asked).any(|(at, _)| {
        let inner = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        !(inner(asked.chars().next()) && inner(text[..at].chars().next_back()))
            && !(asked == "soul" && text[at..].starts_with("soulbound"))
    })
}

/// What a thing is searched by, plain and in lower case.
pub struct Words<'a> {
    pub name: &'a str,
    pub lore: &'a str,
    pub id: &'a str,
    pub short: &'a [String],
}
impl Words<'_> {
    /// How close this is to what is asked, 0 the closest; `None` when it is not that.
    pub fn closest(&self, asked: &[String], in_lore: bool) -> Option<u8> {
        asked.iter().filter_map(|q| self.rank(q, in_lore)).min()
    }

    fn rank(&self, query: &str, lore: bool) -> Option<u8> {
        let shortened = |word: &str| self.short.iter().any(|s| s == word);
        if self.name.starts_with(query) || shortened(query) {
            return Some(0);
        }
        if starts(self.name, query) {
            return Some(1);
        }
        // "aot" on the way to "aotv" and all its likes; two letters would find too much.
        if query.chars().count() >= 3 && self.short.iter().any(|s| s.starts_with(query)) {
            return Some(2);
        }
        // A book is called "Enchanted Book": its enchantment is in its lore and its id.
        let (mut worst, mut rest) = (2, Vec::new());
        for word in query.split_whitespace() {
            if let Some(word) = word.strip_prefix('#') {
                starts(self.lore, word).then_some(())?;
            } else if let Some(word) = word.strip_prefix('@') {
                self.id.contains(word).then_some(())?;
            } else if starts(self.id, word) && !starts(self.name, word) {
                worst = 3;
            } else if !starts(self.name, word) && !shortened(word) {
                rest.push(word);
            }
        }
        if rest.is_empty() {
            return Some(worst);
        }
        // Together: a lore is long enough to have any few words somewhere.
        (lore && starts(self.lore, &rest.join(" "))).then_some(4)
    }
}
/// 1500 as "1.5k": what fits on a slot.
pub fn short(n: f64) -> String {
    let (n, unit) = match n {
        n if n >= 1e9 => (n / 1e9, "B"),
        n if n >= 1e6 => (n / 1e6, "M"),
        n if n >= 1e3 => (n / 1e3, "k"),
        n => (n, ""),
    };
    let digits = usize::from(n < 10.0 && n.fract() > 0.04);
    format!("{n:.digits$}{unit}").replace('.', ",")
}

/// 10800000 as "10,8M": one more digit than `short`.
pub fn brief(n: f64) -> String {
    let (n, unit) = match n {
        n if n >= 999_950_000.0 => (n / 1e9, "B"),
        n if n >= 999_950.0 => (n / 1e6, "M"),
        n if n >= 1e3 => (n / 1e3, "K"),
        n => (n, ""),
    };
    let digits = usize::from(n < 99.95 && !unit.is_empty() && (n * 10.0).round() % 10.0 != 0.0);
    format!("{n:.digits$}{unit}").replace('.', ",")
}

/// 1500000 as "1,500,000", 2.5 as "2,5".
pub fn long(n: f64) -> String {
    let whole = format!("{:.0}", n.trunc());
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if n.fract() > 0.001 {
        out += format!("{:.2}", n.fract()).replace('.', ",").trim_start_matches('0').trim_end_matches('0');
    }
    out
}

/// 5400 as "1h 30m".
pub fn time(seconds: f64) -> String {
    let s = seconds as u64;
    let parts = [(s / 86400, "d"), (s / 3600 % 24, "h"), (s / 60 % 60, "m"), (s % 60, "s")];
    parts.iter().filter(|p| p.0 > 0).map(|(n, unit)| format!("{n}{unit}")).collect::<Vec<_>>().join(" ")
}
