//! `Component.visit`: a text's runs with the style each is drawn in.
use mod_api::text::{TextContent, TextStyle};
use mod_api::*;

/// `a.applyTo(b)`.
pub fn apply_style(a: TextStyle, b: TextStyle) -> TextStyle {
    let mut out = b;
    out.color = a.color.or(out.color);
    out.shadow_color = a.shadow_color.or(out.shadow_color);
    out.bold = a.bold.or(out.bold);
    out.italic = a.italic.or(out.italic);
    out.underlined = a.underlined.or(out.underlined);
    out.strikethrough = a.strikethrough.or(out.strikethrough);
    out.obfuscated = a.obfuscated.or(out.obfuscated);
    out.click = a.click.or(out.click);
    out.hover = a.hover.or(out.hover);
    out.insertion = a.insertion.or(out.insertion);
    out.font = a.font.or(out.font);
    out
}

pub fn runs(h: &dyn Host, text: &Text) -> Vec<(String, TextStyle)> {
    fn go(h: &dyn Host, text: &Text, parent: &TextStyle, out: &mut Vec<(String, TextStyle)>) {
        let style = apply_style(text.style.clone(), parent.clone());
        let own = match &text.content {
            TextContent::Literal(s) => s.clone(),
            _ => {
                let mut own = text.clone();
                own.children.clear();
                crate::cx::string(&own)
            }
        };
        if !own.is_empty() {
            out.push((own, style.clone()));
        }
        text.children.iter().for_each(|c| go(h, c, &style, out));
    }
    let mut out = Vec::new();
    go(h, text, &TextStyle::default(), &mut out);
    out
}

/// `Component.getString`.
pub fn string(_h: &dyn Host, text: &Text) -> String {
    crate::cx::string(text)
}
