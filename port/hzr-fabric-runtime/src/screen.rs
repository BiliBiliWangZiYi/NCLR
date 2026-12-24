//! Screen factories and GUI extraction run at open / input boundaries. A
//! rendered frame only consumes the retained draw list.
use super::*;
use game::at;
const BASE: &str = "net/minecraft/client/gui/screens/inventory/AbstractContainerScreen";
const SCREEN: &str = "net/minecraft/client/gui/screens/Screen";
const EVENT: &str = "net/minecraft/client/input/MouseButtonEvent";
const GFX: &str = "net/minecraft/client/gui/GuiGraphicsExtractor";
const FONT: &str = "net/minecraft/client/gui/Font";
const MC: &str = "net/minecraft/client/Minecraft";
const WINDOW: &str = "com/mojang/blaze3d/platform/Window";
const PIPE: &str = "net/minecraft/client/renderer/RenderPipelines";
const MAX_DRAW: usize = 1536;
#[derive(Clone, Debug, PartialEq)]
pub enum Draw {
    Blit {
        id: String,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        u: i32,
        v: i32,
        tw: i32,
        th: i32,
    },
    Fill {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        color: u32,
    },
}
#[derive(Clone, Debug, Default)]
pub struct Screen {
    pub width: i32,
    pub height: i32,
    pub left: i32,
    pub top: i32,
    pub draws: Vec<Draw>,
}
impl Runtime {
    pub fn start_screen(&mut self, id: &str, title: &str, width: i32, height: i32) -> Result<()> {
        self.vm.begin_callback()?;
        let (vm, h) = (&mut self.vm, &mut self.host);
        let factory = *h.screens.get(id).ok_or("unregistered screen")?;
        let menu = h.game.menu;
        if Some(&at(vm, menu, "#type")?) != h.menus.get(id) {
            return Err("screen mismatch".into());
        }
        let inv = at(vm, at(vm, h.game.client, "player")?, "inventory")?;
        let title = vm.named("net/minecraft/network/chat/MutableComponent", title)?;
        let window = vm.alloc(WINDOW)?;
        let width = I(width.clamp(160, 2048));
        let height = I(height.clamp(120, 2048));
        vm.set(window, "width", width)?;
        vm.set(window, "height", height)?;
        vm.set(h.game.client, "#window", window)?;
        let screen = vm.apply(h, factory, &[menu, inv, title])?;
        if at(vm, screen, "menu")? != menu {
            return Err("invalid screen".into());
        }
        vm.set(screen, "width", width)?;
        vm.set(screen, "height", height)?;
        h.game.screen = screen;
        vm.set(h.game.client, "screen", screen)?;
        vm.call(h, screen, &Method::new(SCREEN, "init", "()V"), &[])?;
        self.collect(&[])?;
        Ok(())
    }
    pub fn render_screen(&mut self, mouse_x: i32, mouse_y: i32) -> Result<Screen> {
        self.vm.begin_callback()?;
        let (vm, h) = (&mut self.vm, &mut self.host);
        let screen = h.game.screen;
        let get = |s| at(vm, screen, s).and_then(|v| v.int());
        let mut info = Screen {
            width: get("imageWidth")?,
            height: get("imageHeight")?,
            left: get("leftPos")?,
            top: get("topPos")?,
            draws: Vec::new(),
        };
        if !(1..=1024).contains(&info.width)
            || !(1..=1024).contains(&info.height)
            || info.left.unsigned_abs() > 2048
            || info.top.unsigned_abs() > 2048
        {
            return Err("invalid screen size".into());
        }
        let g = vm.alloc(GFX)?;
        h.game.draws.clear();
        vm.call(
            h,
            screen,
            &Method::new(
                BASE,
                "extractRenderState",
                "(Lnet/minecraft/client/gui/GuiGraphicsExtractor;IIF)V",
            ),
            &[g, I(mouse_x), I(mouse_y), F(0.)],
        )?;
        info.draws = std::mem::take(&mut h.game.draws);
        self.collect(&[])?;
        Ok(info)
    }
    pub fn screen_click(&mut self, x: f64, y: f64, button: i32) -> Result<bool> {
        self.vm.begin_callback()?;
        let (vm, h) = (&mut self.vm, &mut self.host);
        let e = vm.alloc(EVENT)?;
        for (k, v) in [("x", D(x)), ("y", D(y)), ("button", I(button))] {
            vm.set(e, k, v)?;
        }
        let before = h.game.sent.len();
        let screen = h.game.screen;
        let result = vm.call(
            h,
            screen,
            &Method::new(
                BASE,
                "mouseClicked",
                "(Lnet/minecraft/client/input/MouseButtonEvent;Z)Z",
            ),
            &[e, I(0)],
        );
        let handled = match result.and_then(|v| v.boolean()) {
            Ok(b) => b || h.game.sent.len() > before,
            Err(e) => {
                h.game.sent.truncate(before);
                return Err(e);
            }
        };
        self.collect(&[])?;
        Ok(handled)
    }
}
pub(super) fn field(vm: &mut Vm, m: &Method) -> Result<Option<Value>> {
    Ok(Some(match (m.owner.as_str(), m.name.as_str()) {
        (PIPE, _) => vm.intern(bindings::class(&m.desc)?, &m.name)?,
        _ => return Ok(None),
    }))
}
fn draw(h: &mut Host, cmd: Draw) -> Result<()> {
    if h.game.draws.len() >= MAX_DRAW {
        return Err("draw limit".into());
    }
    h.game.draws.push(cmd);
    Ok(())
}
pub(super) fn binding(
    h: &mut Host,
    vm: &mut Vm,
    m: &Method,
    o: Value,
    a: &[Value],
) -> Result<Option<Value>> {
    let (c, n) = (m.owner.as_str(), m.name.as_str());
    let value = match (c, n, a) {
        (MC, "getWindow", []) => at(vm, o, "#window")?,
        (WINDOW, "getGuiScaledHeight", []) => at(vm, o, "height")?,
        (WINDOW, "getGuiScaledWidth", []) => at(vm, o, "width")?,
        (BASE, "<init>", [menu, inv, title]) => {
            let font = vm.intern(FONT, "default")?;
            let children = vm.alloc("java/util/ArrayList")?;
            for (key, v) in [
                ("menu", *menu),
                ("inventory", *inv),
                ("title", *title),
                ("minecraft", h.game.client),
                ("font", font),
                ("imageWidth", I(176)),
                ("imageHeight", I(166)),
                ("children", children),
                ("hoveredSlot", Null),
            ] {
                vm.set(o, key, v)?;
            }
            Void
        }
        (BASE | SCREEN, "init", []) => {
            for (d, dim, at_key) in [
                ("width", "imageWidth", "leftPos"),
                ("height", "imageHeight", "topPos"),
            ] {
                let p = at(vm, o, d)?.int()?.wrapping_sub(at(vm, o, dim)?.int()?) / 2;
                vm.set(o, at_key, I(p))?;
            }
            Void
        }
        (BASE, "getMenu", []) => at(vm, o, "menu")?,
        (BASE | SCREEN, "addRenderableWidget" | "addWidget", [widget]) => {
            let list = at(vm, o, "children")?;
            if vm.obj(list)?.elements.len() >= 128 {
                return Err("widget count".into());
            }
            vm.reserve(32)?;
            vm.obj_mut(list)?.elements.push(*widget);
            *widget
        }
        (BASE | SCREEN, "clearWidgets", []) => {
            vm.obj_mut(at(vm, o, "children")?)?.elements.clear();
            Void
        }
        (BASE | SCREEN, "getFocused", []) => vm.obj(o)?.get("#focus").unwrap_or(Null),
        (BASE | SCREEN, "setFocused", [focus]) => {
            vm.set(o, "#focus", *focus)?;
            Void
        }
        (BASE | SCREEN, "children", []) => at(vm, o, "children")?,
        (BASE | SCREEN, "getFont", []) => at(vm, o, "font")?,
        (BASE | SCREEN, "getMinecraft", []) => at(vm, o, "minecraft")?,
        (BASE | SCREEN, "extractRenderState" | "extractContents", [g, x, y, t]) => {
            vm.call(
                h,
                o,
                &Method::new(
                    BASE,
                    "extractBackground",
                    "(Lnet/minecraft/client/gui/GuiGraphicsExtractor;IIF)V",
                ),
                &[*g, *x, *y, *t],
            )?;
            Void
        }
        (BASE | SCREEN, "extractBackground" | "extractTooltip" | "extractCarriedItem", _) => Void,
        (BASE | SCREEN, "mouseClicked", _) => I(0),
        (EVENT, "x" | "y" | "button", []) => at(vm, o, n)?,
        (GFX, "blit", [_, id, I(x), I(y), F(u), F(v), I(w), I(height), I(tw), I(th)]) => {
            let id = vm.text(*id)?;
            if id.len() > 256 {
                return Err("texture name".into());
            }
            draw(
                h,
                Draw::Blit {
                    id: id.to_owned(),
                    x: *x,
                    y: *y,
                    w: *w,
                    h: *height,
                    u: *u as i32,
                    v: *v as i32,
                    tw: *tw,
                    th: *th,
                },
            )?;
            Void
        }
        (GFX, "fill", [.., I(x), I(y), I(x2), I(y2), I(col)]) => {
            draw(
                h,
                Draw::Fill {
                    x: *x,
                    y: *y,
                    w: x2.saturating_sub(*x),
                    h: y2.saturating_sub(*y),
                    color: *col as u32,
                },
            )?;
            Void
        }
        (GFX, "setTooltipForNextFrame" | "fakeItem", _) => Void,
        _ => return Ok(None),
    };
    Ok(Some(value))
}
