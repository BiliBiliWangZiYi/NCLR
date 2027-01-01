//! Os estados dos blocos e as emendas: que pedaço cada móvel mostra, pelos vizinhos. Sem nada do jogo, para poder testar.
use crate::tabela::COLORS;

pub const NS: &str = "modern_house:";
pub type Pos = [i32; 3];
pub type Look<'a> = &'a dyn Fn(Pos) -> Option<St>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Sofa, Chair, Cabinet, WallCabinet, Sink, Curtain, Rug, Bed, CoffeeTable, DiningTable, Stove, Fridge, FridgeTop, Bookcase,
    BookcaseTop, Stand, Tv, FloorLamp, CeilingLamp, Switch, Aquarium, GlassDoor, Scarecrow, Clock, DigitalClock, Toilet, Shower, CoffeeMaker, Doorbell,
    LedStrip, TableLamp, Pendant, Sconce, Post,
}
use Kind::*;

/// O móvel e a cor dele, pelo nome do bloco.
pub fn kind(id: &str) -> Option<(Kind, Option<&'static str>)> {
    let name = id.strip_prefix(NS)?;
    let plain = match name {
        "coffee_table" => CoffeeTable, "dining_table" => DiningTable, "stove" => Stove, "refrigerator" => Fridge, "refrigerator_top" => FridgeTop,
        "bookcase" => Bookcase, "bookcase_top" => BookcaseTop, "tv_stand" => Stand, "television" => Tv, "floor_lamp" => FloorLamp,
        "ceiling_lamp" => CeilingLamp, "light_switch" => Switch, "aquarium" => Aquarium, "glass_door" => GlassDoor, "scarecrow" => Scarecrow, "wall_clock" => Clock, "digital_clock" => DigitalClock,
        "toilet" => Toilet, "shower" => Shower, "coffee_maker" => CoffeeMaker, "doorbell" => Doorbell, "wall_sconce" => Sconce, "garden_post" => Post,
        _ => {
            return COLORS.iter().find_map(|(c, _)| {
                let k = match name.strip_prefix(c)?.strip_prefix('_')? {
                    "sofa" => Sofa, "chair" => Chair, "cabinet" => Cabinet, "wall_cabinet" => WallCabinet, "sink" => Sink, "curtain" => Curtain,
                    "rug" => Rug, "modern_bed" => Bed, "led_strip" => LedStrip, "table_lamp" => TableLamp, "pendant_lamp" => Pendant,
                    _ => return None,
                };
                Some((k, Some(*c)))
            });
        }
    };
    Some((plain, None))
}

/// Um estado escrito por extenso: `modern_house:cyan_sofa[facing=south,shape=left]`.
#[derive(Clone, Debug, PartialEq)]
pub struct St {
    pub id: String,
    props: Vec<(String, String)>,
}

impl St {
    pub fn parse(s: &str) -> St {
        let (id, rest) = s.split_once('[').unwrap_or((s, ""));
        let props = rest.trim_end_matches(']').split(',').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect();
        St { id: id.into(), props }
    }
    pub fn get(&self, k: &str) -> &str {
        self.props.iter().find(|(a, _)| a == k).map_or("", |(_, v)| v)
    }
    pub fn is(&self, k: &str, v: &str) -> bool {
        self.get(k) == v
    }
    pub fn on(&self, k: &str) -> bool {
        self.is(k, "true")
    }
    /// Muda uma propriedade que o bloco tem; as que ele não tem ficam de fora.
    pub fn with(mut self, k: &str, v: &str) -> St {
        if let Some(p) = self.props.iter_mut().find(|(a, _)| a == k) {
            p.1 = v.into();
        }
        self
    }
    pub fn flag(self, k: &str, v: bool) -> St {
        self.with(k, if v { "true" } else { "false" })
    }
    pub fn text(&self) -> String {
        if self.props.is_empty() {
            return self.id.clone();
        }
        let p: Vec<String> = self.props.iter().map(|(k, v)| format!("{k}={v}")).collect();
        format!("{}[{}]", self.id, p.join(","))
    }
    pub fn kind(&self) -> Option<Kind> {
        kind(&self.id).map(|k| k.0)
    }
    pub fn color(&self) -> Option<&'static str> {
        kind(&self.id)?.1
    }
    /// O mesmo móvel, com o mesmo estado, em outra cor. `None` se ele não tem cor ou já é dessa.
    pub fn painted(&self, color: &str) -> Option<St> {
        let old = self.color()?;
        let rest = self.id.strip_prefix(NS)?.strip_prefix(old)?;
        (old != color).then(|| St { id: format!("{NS}{color}{rest}"), props: self.props.clone() })
    }
    pub fn facing(&self) -> &str {
        self.get("facing")
    }
}

pub const SIDES: [&str; 4] = ["north", "east", "south", "west"];
pub fn turn(d: &str, quarters: usize) -> &'static str {
    SIDES[(SIDES.iter().position(|s| *s == d).unwrap_or(0) + quarters) % 4]
}
pub fn back(d: &str) -> &'static str {
    turn(d, 2)
}
/// O lado esquerdo e o direito de quem olha o móvel de frente.
pub fn left(front: &str) -> &'static str {
    turn(front, 1)
}
pub fn right(front: &str) -> &'static str {
    turn(front, 3)
}
pub fn at(p: Pos, d: &str) -> Pos {
    let v = match d {
        "north" => [0, 0, -1],
        "south" => [0, 0, 1],
        "west" => [-1, 0, 0],
        "east" => [1, 0, 0],
        "up" => [0, 1, 0],
        _ => [0, -1, 0],
    };
    [p[0] + v[0], p[1] + v[1], p[2] + v[2]]
}
/// Para onde o jogador olha.
pub fn looking(yaw: f32) -> &'static str {
    ["south", "west", "north", "east"][((yaw / 90.0 + 0.5).floor() as i32 & 3) as usize]
}

/// Vizinhos dos dois lados: o pedaço da fila que este bloco é.
fn line(l: bool, r: bool) -> &'static str {
    match (l, r) {
        (false, false) => "single",
        (false, true) => "left",
        (true, true) => "middle",
        (true, false) => "right",
    }
}

fn sofa(look: Look<'_>, p: Pos, st: &St) -> &'static str {
    let f = st.facing();
    let same = |d: &str| look(at(p, d)).filter(|s| s.id == st.id);
    // Quem está na frente, virado de lado, encosta aqui: este é o canto.
    if let Some(s) = same(f) {
        if s.facing() == right(f) {
            return "corner_left";
        }
        if s.facing() == left(f) {
            return "corner_right";
        }
    }
    // Do lado: outro igual, ou o canto de que este sofá sai.
    // O canto está ao lado `d` e olha para cá, de lado para mim.
    let joins = |d: &str| same(d).is_some_and(|s| s.facing() == f || s.facing() == back(d));
    line(joins(left(f)), joins(right(f)))
}

fn curtain_height(up: bool, down: bool) -> &'static str {
    match (up, down) {
        (false, false) => "single",
        (false, true) => "top",
        (true, true) => "middle",
        (true, false) => "bottom",
    }
}

/// As camas se juntam de duas em duas, a partir da ponta esquerda da fila.
fn bed_side(look: Look<'_>, p: Pos, st: &St) -> &'static str {
    let (l, r) = (turn(st.facing(), 3), turn(st.facing(), 1));
    let same = |q: Pos| look(q).is_some_and(|s| s.id == st.id && s.facing() == st.facing() && s.get("part") == st.get("part"));
    let (mut n, mut q) = (0, at(p, l));
    while n < 32 && same(q) {
        n += 1;
        q = at(q, l);
    }
    match (n % 2, same(at(p, r))) {
        (1, _) => "right",
        (_, true) => "left",
        _ => "single",
    }
}

/// O lado em que a porta encosta na dupla dela, longe da dobradiça.
pub fn door_free_side(st: &St) -> &'static str {
    if st.is("hinge", "left") { turn(st.facing(), 1) } else { turn(st.facing(), 3) }
}
pub fn door_pair(look: Look<'_>, p: Pos, st: &St) -> Option<(Pos, St)> {
    let q = at(p, door_free_side(st));
    look(q).filter(|s| s.id == st.id && s.facing() == st.facing() && s.get("half") == st.get("half") && s.get("hinge") != st.get("hinge")).map(|s| (q, s))
}

/// A cor de um corante do jogo, pelo nome do item.
pub fn dye(held: &str) -> Option<&'static str> {
    let name = held.strip_prefix("minecraft:")?.strip_suffix("_dye")?;
    COLORS.iter().map(|(c, _)| *c).find(|c| *c == name)
}
/// Os blocos que mudam de cor num clique em `p`: a cama inteira, a cortina inteira ou só o próprio bloco.
pub fn paints(look: Look<'_>, p: Pos, color: &str) -> Vec<(Pos, St)> {
    let Some(st) = look(p) else { return Vec::new() };
    let all = match st.kind() {
        Some(Curtain) => joined(look, p, 1024),
        Some(LedStrip | Pendant) => lamp(look, p),
        Some(Bed) => {
            let q = at(p, if st.is("part", "head") { back(st.facing()) } else { st.facing() });
            let other = look(q).filter(|o| o.id == st.id && o.facing() == st.facing() && o.get("part") != st.get("part"));
            std::iter::once((p, st)).chain(other.map(|o| (q, o))).collect()
        }
        _ => vec![(p, st)],
    };
    all.into_iter().filter_map(|(q, s)| Some((q, s.painted(color)?))).collect()
}

/// A outra parte de um móvel de dois blocos: onde fica e como ela é.
pub fn partner(st: &St) -> Option<(&'static str, St)> {
    let named = |d, id: &str| Some((d, St { id: format!("{NS}{id}"), props: st.props.clone() }));
    match st.kind()? {
        Fridge => named("up", "refrigerator_top"),
        FridgeTop => named("down", "refrigerator"),
        Bookcase => named("up", "bookcase_top"),
        BookcaseTop => named("down", "bookcase"),
        FloorLamp | Scarecrow | Shower if st.is("half", "lower") => Some(("up", st.clone().with("half", "upper"))),
        FloorLamp | Scarecrow | Shower => Some(("down", st.clone().with("half", "lower"))),
        Tv if st.is("part", "left") => Some((right(st.facing()), st.clone().with("part", "right"))),
        Tv => Some((left(st.facing()), st.clone().with("part", "left"))),
        _ => None,
    }
}
/// Se a outra parte ainda está lá.
pub fn partner_stands(look: Look<'_>, p: Pos, st: &St) -> bool {
    partner(st).is_none_or(|(d, want)| {
        look(at(p, d)).is_some_and(|s| s.id == want.id && s.facing() == want.facing() && s.get("half") == want.get("half") && s.get("part") == want.get("part"))
    })
}

/// O estado com as emendas acertadas pelos vizinhos.
pub fn fit(look: Look<'_>, p: Pos, st: &St) -> St {
    let new = st.clone();
    let beside = |d: &str| look(at(p, d)).is_some_and(|s| s.id == st.id && s.facing() == st.facing());
    let f = st.facing();
    match st.kind() {
        Some(Sofa) => new.with("shape", sofa(look, p, st)),
        Some(Stand) => new.with("shape", line(beside(left(f)), beside(right(f)))),
        Some(Shower) => {
            // Só emenda com a mesma metade do vizinho: um box meio bloco acima não é o mesmo.
            let next = |d: &str| look(at(p, d)).is_some_and(|s| s.id == st.id && s.facing() == f && s.get("half") == st.get("half"));
            new.with("shape", line(next(left(f)), next(right(f))))
        }
        Some(Aquarium) => fit_tank(look, p, st),
        Some(Curtain) => new.with("side", line(beside(left(f)), beside(right(f)))).with("height", curtain_height(beside("up"), beside("down"))),
        Some(CoffeeTable | DiningTable) => {
            // A mesa cresce para os quatro lados; o pé fica nas quinas de fora.
            SIDES.iter().fold(new, |s, d| s.flag(d, look(at(p, d)).is_some_and(|n| n.id == st.id)))
        }
        Some(Rug) => {
            let color = st.color().unwrap_or("");
            SIDES.iter().fold(new, |s, d| {
                let on = look(at(p, d)).is_some_and(|n| n.id == st.id || n.is("rug", color));
                s.flag(d, on)
            })
        }
        Some(LedStrip) => {
            // Emenda e faz canto como o sofá, só com a fita da mesma altura.
            let level = |q: Pos| look(q).filter(|s| s.get("half") == st.get("half"));
            let beyond = at(at(p, back(f)), if st.is("half", "top") { "up" } else { "down" });
            new.with("shape", sofa(&level, p, st)).flag("spill", wall(&look(beyond)))
        }
        Some(Sconce) => {
            let behind = at(p, back(f));
            new.flag("up", wall(&look(at(behind, "up")))).flag("down", wall(&look(at(behind, "down"))))
        }
        // Empilhados, crescem: a luz fica só na ponta.
        Some(TableLamp) => new.with("drop", drop_onto(&look(at(p, "down")))),
        Some(Pendant | Post) => new.with("height", curtain_height(beside("up"), beside("down"))),
        Some(Bed) => new.with("side", bed_side(look, p, st)),
        Some(GlassDoor) => new.flag("sliding", door_pair(look, p, st).is_some()),
        Some(Tv) => {
            // As duas metades na mesma altura: só fica baixa com rack debaixo das duas.
            let rack = |q: Pos| look(at(q, "down")).is_some_and(|s| s.kind() == Some(Stand));
            let other = partner(st).map_or(p, |(d, _)| at(p, d));
            new.flag("on_stand", rack(p) && rack(other))
        }
        _ => new,
    }
}

/// Blocos que saem do lugar quando se põe outro em cima.
pub fn replaceable(s: &Option<St>) -> bool {
    s.as_ref().is_some_and(|s| {
        matches!(
            s.id.as_str(),
            "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" | "minecraft:water" | "minecraft:short_grass" | "minecraft:fern" | "minecraft:tall_grass" | "minecraft:snow" | "minecraft:dead_bush" | "minecraft:vine"
        )
    })
}

/// Se há parede ali: um bloco que não sai do lugar e não é um móvel nosso.
fn wall(s: &Option<St>) -> bool {
    s.as_ref().is_some_and(|b| b.kind().is_none()) && !replaceable(s)
}
/// Quanto falta para o alto do bloco de baixo, em pixels: o abajur desce isso para encostar nele.
fn drop_onto(below: &Option<St>) -> &'static str {
    let Some(b) = below else { return "0" };
    match b.kind() {
        Some(Stand) => "6",
        Some(CoffeeTable) => "8",
        None if b.id.ends_with("_slab") && b.is("type", "bottom") => "8",
        _ => "0",
    }
}
/// Se o clique é para pôr o que está na mão em cima do móvel, em vez de abrir a tela dele.
pub fn sets_on_top(st: &St, held: &str, face: &str) -> bool {
    face == "up" && kind(held).is_some() && matches!(st.kind(), Some(Cabinet | WallCabinet | Stand | FridgeTop | BookcaseTop | Stove))
}
/// Onde ficam os braços do poste, contados a partir da frente dele. O da frente existe sempre.
const ARMS: [&str; 3] = ["left", "back", "right"];
/// O que um poste a mais faz num poste que já está lá.
#[derive(Debug, PartialEq)]
pub enum Post2 {
    /// Mais um lampião na ponta, para o lado clicado.
    Arm(Pos, St),
    /// Mais um bloco de altura: a ponta nova leva os braços da antiga.
    Taller { old: (Pos, St), new: (Pos, St) },
    Full,
}
pub fn add_post(look: Look<'_>, p: Pos, face: &str) -> Option<Post2> {
    let st = look(p).filter(|s| s.kind() == Some(Post))?;
    let tip = |s: &St| s.is("height", "single") || s.is("height", "top");
    if tip(&st) && SIDES.contains(&face) {
        let arm = (1..4).find(|n| turn(st.facing(), *n) == face).map(|n| ARMS[n - 1]);
        if let Some(arm) = arm.filter(|a| !st.on(a)) {
            return Some(Post2::Arm(p, st.flag(arm, true)));
        }
    }
    let Some(q) = grows_at(look, p) else { return Some(Post2::Full) };
    let old = at(q, "down");
    let head = look(old)?;
    let bare = ARMS.iter().fold(head.clone(), |s, a| s.flag(a, false));
    Some(Post2::Taller { old: (old, bare), new: (q, head) })
}
/// Onde uma luz destas se segura. Sem isso ela não fica.
pub fn hangs_on(st: &St) -> Option<&'static str> {
    match st.kind()? {
        Switch | Doorbell | Clock | DigitalClock | LedStrip | Sconce => Some(back(st.facing())),
        CeilingLamp | Pendant => Some("up"),
        Post => Some("down"),
        _ => None,
    }
}
/// Todos os blocos que acendem juntos com este: a fita emendada, o pendente ou o poste inteiro. As outras lâmpadas são uma só.
pub fn lamp(look: Look<'_>, p: Pos) -> Vec<(Pos, St)> {
    let Some(first) = look(p) else { return Vec::new() };
    let ways: &[&str] = match first.kind() {
        Some(LedStrip) => &SIDES,
        Some(Pendant | Post) => &["up", "down"],
        _ => return vec![(p, first)],
    };
    let mut all = vec![(p, first.clone())];
    let mut i = 0;
    while i < all.len() && all.len() < 1024 {
        let q = all[i].0;
        i += 1;
        for d in ways {
            let n = at(q, d);
            if all.iter().any(|a| a.0 == n) {
                continue;
            }
            if let Some(s) = look(n).filter(|s| s.id == first.id && s.get("half") == first.get("half")) {
                all.push((n, s));
            }
        }
    }
    all
}
/// O lugar vago na ponta de um poste ou pendente, para fazê-lo crescer.
pub fn grows_at(look: Look<'_>, p: Pos) -> Option<Pos> {
    let st = look(p)?;
    let d = match st.kind()? {
        Post => "up",
        Pendant => "down",
        _ => return None,
    };
    let mut q = at(p, d);
    while look(q).is_some_and(|s| s.id == st.id) {
        q = at(q, d);
    }
    replaceable(&look(q)).then_some(q)
}

/// Como o móvel nasce: virado para quem põe, na linha dos iguais ao lado, e só onde cabe. `None` não deixa pôr.
pub fn place(look: Look<'_>, p: Pos, st: St, clicked: Pos, face: &str, look_dir: &str) -> Option<St> {
    let kind = st.kind()?;
    let front = back(look_dir);
    let wall = SIDES.contains(&face);
    let mut st = match kind {
        Switch | Doorbell | Clock | DigitalClock | Sconce if wall => st.with("facing", face),
        LedStrip => {
            // Clicando na ponta de outra fita, segue a linha dela.
            let next = look(clicked).filter(|s| s.kind() == Some(LedStrip));
            match next {
                Some(s) if face == s.facing() || face == back(s.facing()) => return None,
                Some(s) => st.with("facing", s.facing()).with("half", s.get("half")),
                None if wall => st.with("facing", face),
                // No teto ou debaixo de um armário fica no alto; no chão, embaixo. Sempre encostada na parede em frente ao jogador.
                None => st.with("facing", front).with("half", if face == "down" { "top" } else { "bottom" }),
            }
        }
        Post => {
            // Em cima de outro, vira para o mesmo lado.
            let f = look(at(p, "down")).filter(|s| s.kind() == Some(Post)).map_or(front.to_string(), |s| s.facing().to_string());
            st.with("facing", &f)
        }
        // Clicado em outro aquário, de qualquer lado, continua o mesmo.
        Aquarium if look(clicked).is_some_and(|s| s.kind() == Some(Aquarium)) => {
            let f = look(clicked).map_or(front.to_string(), |s| s.facing().to_string());
            st.with("facing", &f)
        }
        // No chão, o que fecha um quadrado vira para o lado dos outros, esteja o jogador onde estiver.
        Aquarium => {
            let f = SIDES.iter().filter_map(|d| look(at(p, d))).filter(|s| s.kind() == Some(Aquarium)).map(|s| s.facing().to_string());
            let closes = |f: &String| squared(&|q| if q == p { Some(st.clone().with("facing", f)) } else { look(q) }, p, f);
            let f = f.into_iter().find(closes).unwrap_or(front.to_string());
            st.with("facing", &f)
        }
        WallCabinet | Cabinet | Curtain | Stand | Sink if wall => {
            // Encostado num igual, segue a linha dele.
            let next = look(clicked).filter(|s| s.kind() == Some(kind) && s.facing() != face && s.facing() != back(face));
            let f = match next {
                Some(s) => s.facing().to_string(),
                None if matches!(kind, WallCabinet | Curtain) => face.to_string(),
                None => front.to_string(),
            };
            st.with("facing", &f)
        }
        _ => st.with("facing", front),
    };
    match kind {
        _ if hangs_on(&st).is_some_and(|d| replaceable(&look(at(p, d)))) => return None,
        Curtain => {
            let next = SIDES.iter().chain(&["up", "down"]).find_map(|d| look(at(p, d)).filter(|s| s.id == st.id && s.facing() == st.facing()));
            if let Some(s) = next {
                st = st.with("open", s.get("open"));
            }
        }
        _ => {}
    }
    if matches!(kind, LedStrip | Pendant | Post) {
        // Emendada numa que já está acesa, nasce acesa.
        let near = SIDES.iter().chain(&["up", "down"]).map(|d| at(p, d)).filter(|q| lamp(&|n| if n == p { Some(st.clone()) } else { look(n) }, p).iter().any(|a| a.0 == *q));
        let on = near.into_iter().any(|q| look(q).is_some_and(|s| s.on("lit")));
        st = st.flag("lit", on);
    }
    if let Some((d, _)) = partner(&st) {
        if !replaceable(&look(at(p, d))) {
            return None;
        }
    }
    Some(fit(look, p, &st))
}

/// Todos os blocos iguais, encostados e virados para o mesmo lado: a cortina inteira.
pub fn joined(look: Look<'_>, p: Pos, max: usize) -> Vec<(Pos, St)> {
    joined_to(look, p, max, &["north", "south", "west", "east", "up", "down"])
}
/// De que jeito um bloco de aquário está: na fila de lado, com o fundo azul (ou sozinho); na fila que foge de quem olha, tampada e
/// com vidro em volta; ou no tanque aberto, que é qualquer um que caiba num quadrado de dois por dois.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tank {
    Row,
    Deep,
    Open,
}
/// Se em `p` há um aquário virado para `f`.
fn glass(look: Look<'_>, p: Pos, f: &str) -> bool {
    look(p).is_some_and(|s| s.kind() == Some(Aquarium) && s.facing() == f)
}
fn squared(look: Look<'_>, p: Pos, f: &str) -> bool {
    glass(look, p, f)
        && [left(f), right(f)].iter().any(|a| glass(look, at(p, a), f) && [f, back(f)].iter().any(|b| glass(look, at(p, b), f) && glass(look, at(at(p, a), b), f)))
}
/// Pelos vizinhos, o jeito que o aquário em `p`, virado para `f`, tem de ter. `None` se lá não há um.
fn tank_kind(look: Look<'_>, p: Pos, f: &str) -> Option<Tank> {
    if !glass(look, p, f) {
        return None;
    }
    if squared(look, p, f) {
        return Some(Tank::Open);
    }
    // O tanque aberto tem a parede dele: quem encosta nele sem fazer quadrado fica à parte.
    let thin = |q: Pos| glass(look, q, f) && !squared(look, q, f);
    let beside = |q: Pos| thin(at(q, left(f))) || thin(at(q, right(f)));
    let deep = !beside(p) && [f, back(f)].iter().any(|d| thin(at(p, d)) && !beside(at(p, d)));
    Some(if deep { Tank::Deep } else { Tank::Row })
}
fn fit_tank(look: Look<'_>, p: Pos, st: &St) -> St {
    let f = st.facing();
    // Ao pôr, o bloco ainda não está no mundo.
    let look = |q: Pos| if q == p { Some(st.clone()) } else { look(q) };
    let me = tank_kind(&look, p, f);
    let with = |d: &str| tank_kind(&look, at(p, d), f) == me;
    let (l, r) = if me == Some(Tank::Deep) { (false, false) } else { (with(left(f)), with(right(f))) };
    let (front, behind) = if me == Some(Tank::Row) { (false, false) } else { (with(f), with(back(f))) };
    st.clone().with("shape", line(l, r)).with("height", curtain_height(with("up"), with("down"))).flag("front", front).flag("back", behind)
}
/// O mesmo, lido do que já está escrito no bloco.
pub fn tank_of(st: &St) -> Tank {
    match (st.on("front") || st.on("back"), st.is("shape", "single")) {
        (false, _) => Tank::Row,
        (true, true) => Tank::Deep,
        (true, false) => Tank::Open,
    }
}
/// Se dois blocos encostados são do mesmo aquário.
pub fn same_tank(a: &St, b: &St) -> bool {
    a.id == b.id && a.facing() == b.facing() && tank_of(a) == tank_of(b)
}
/// O aquário inteiro, a partir do bloco `p`.
pub fn tank(look: Look<'_>, p: Pos) -> Vec<(Pos, St)> {
    let Some(st) = look(p) else { return Vec::new() };
    let (f, kind) = (st.facing(), tank_of(&st));
    let ways: Vec<&str> = [("up", true), ("down", true), (left(f), kind != Tank::Deep), (right(f), kind != Tank::Deep), (f, kind != Tank::Row), (back(f), kind != Tank::Row)].into_iter().filter(|w| w.1).map(|w| w.0).collect();
    let same = |q: Pos| look(q).filter(|s| same_tank(s, &st));
    joined_to(&same, p, 512, &ways)
}
fn joined_to(look: Look<'_>, p: Pos, max: usize, ways: &[&str]) -> Vec<(Pos, St)> {
    let Some(first) = look(p) else { return Vec::new() };
    let mut seen = std::collections::HashSet::from([p]);
    let mut out = vec![(p, first.clone())];
    let mut i = 0;
    while i < out.len() && out.len() < max {
        let q = out[i].0;
        i += 1;
        for d in ways {
            let n = at(q, d);
            if seen.insert(n) {
                if let Some(s) = look(n).filter(|s| s.id == first.id && s.facing() == first.facing()) {
                    out.push((n, s));
                }
            }
        }
    }
    out
}

/// Quantos blocos de aquário há a partir de um, para cada lado.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Room {
    pub left: i32,
    pub right: i32,
    pub down: i32,
    pub up: i32,
    pub back: i32,
    pub front: i32,
}
/// A maior caixa de aquário em volta de um bloco: é onde o peixe nada. `has` responde pelo bloco a tantos para a direita, para cima e para a frente.
pub fn basin(has: &dyn Fn(i32, i32, i32) -> bool) -> Room {
    const FAR: i32 = 7;
    let run = |step: &dyn Fn(i32) -> bool| (1..=FAR).take_while(|n| step(*n)).count() as i32;
    let (l, r) = (run(&|n| has(-n, 0, 0)), run(&|n| has(n, 0, 0)));
    let row = |z: i32| (-l..=r).all(|x| has(x, 0, z));
    let (b, f) = (run(&|n| row(-n)), run(&|n| row(n)));
    let floor = |y: i32| (-l..=r).all(|x| (-b..=f).all(|z| has(x, y, z)));
    Room { left: l, right: r, down: run(&|n| floor(-n)), up: run(&|n| floor(n)), back: b, front: f }
}

/// As poses do espantalho, na ordem em que o clique as troca.
pub const POSES: [&str; 8] = ["classico", "aceno", "dormindo", "assombracao", "pensador", "dab", "heroi", "chapeu"];
pub fn next_pose(now: &str) -> &'static str {
    POSES[(POSES.iter().position(|p| *p == now).unwrap_or(POSES.len() - 1) + 1) % POSES.len()]
}

/// Quantos canais a TV tem.
pub const CHANNELS: usize = 5;
/// O que o botão de canal do controle faz com a TV: se ela fica ligada e em que canal. Desligada, ela liga onde parou.
/// Para quem está sentado, depois do último canal ela desliga, porque agachar levantaria a pessoa do sofá.
pub fn next_channel(tv: &St, seated: bool) -> (bool, String) {
    let now = tv.get("channel").parse::<usize>().unwrap_or(1);
    match (tv.on("on"), now >= CHANNELS) {
        (false, _) => (true, now.to_string()),
        (true, true) => (!seated, "1".into()),
        (true, false) => (true, (now + 1).to_string()),
    }
}
/// A TV para onde o controle aponta: a primeira na linha do olhar até `far` blocos, onde a vista bate em alguma coisa.
/// A tela passa um pouco do bloco dela, para cima ou para baixo; por isso, sem uma na mira, vale a de um bloco acima ou abaixo.
pub fn aimed(look: Look<'_>, eye: [f64; 3], dir: [f64; 3], far: f64) -> Option<(Pos, St)> {
    let mut path: Vec<Pos> = Vec::new();
    for n in 0..=(far / 0.1).ceil() as i32 {
        let t = (f64::from(n) * 0.1).min(far);
        let p = [0, 1, 2].map(|i| (eye[i] + dir[i] * t).floor() as i32);
        if path.last() != Some(&p) {
            path.push(p);
        }
    }
    let tv = |p: Pos| look(p).filter(|s| s.kind() == Some(Tv)).map(|s| (p, s));
    path.iter().find_map(|p| tv(*p)).or_else(|| path.iter().find_map(|p| tv(at(*p, "down")).or_else(|| tv(at(*p, "up")))))
}

/// As cores do axolote, na ordem do jogo.
pub const AXOLOTLS: [&str; 5] = ["lucy", "wild", "gold", "cyan", "blue"];
/// Como se desenha o axolote de um balde escrito por extenso: a cor, mais 5 se é filhote. -1 é nenhum.
pub fn axolotl_look(bucket: &str) -> i32 {
    if bucket.is_empty() {
        return -1;
    }
    let after = |k: &str| bucket.find(k).map(|i| bucket[i + k.len()..].trim_start_matches(['"', '\'', ':', ' ']));
    let color = after("axolotl/variant").and_then(|t| AXOLOTLS.iter().position(|c| t.starts_with(c))).unwrap_or(0) as i32;
    let baby = ["Age", "age"].iter().any(|k| after(k).is_some_and(|t| t.starts_with('-')));
    color + if baby { 5 } else { 0 }
}
