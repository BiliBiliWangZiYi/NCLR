//! One editor per confirmed window. Only the server supplies identity and
//! selectable ordinals. Presentation choices cannot affect the wire format.
use super::super::semantic::{OptionStyle, Plan};
use super::{
    Draw, Layout, Session,
    translated::{Label, clean, read_display},
};
use crate::ui::EditBox;
use horizon_protocol::{
    buf::{Reader, Writer},
    packets::configuration::CustomPayload,
};
use hzr_export_models::semantic::{EditForm, FormPart, FormValue, Scalar};
use hzr_java_runtime::{Error, Result};

fn error(e: impl std::fmt::Display) -> Error {
    Error::new(e.to_string())
}

pub(super) struct Form {
    pub(super) channel: String,
    field: EditBox,
    key: u128,
    output: Vec<FormValue>,
    close_after_send: bool,
    label: &'static str,
    option_label: &'static str,
    detail: String,
    blocked: Option<String>,
    choices: Vec<(i32, String)>,
    selected: Option<usize>,
    buttons: bool,
    has_option: bool,
    submitted: bool,
    cancel: bool,
}

impl Form {
    pub(super) fn decode(
        spec: &EditForm,
        plan: &Plan,
        extra: &[u8],
        session: &Session,
    ) -> Result<Self> {
        if extra.len() > 65536
            || spec.fields.len() > 24
            || spec.variants.len() > 64
            || !(1..=2048).contains(&spec.limit)
        {
            return Err("invalid form bounds".into());
        }
        let mut r = Reader::new(extra).with_fabric(&session.codecs);
        let mut key = None;
        let mut initial = None;
        let mut ordinal = None;
        let mut choices = Vec::new();
        let mut blocked = None;
        let mut detail = String::new();
        let style = plan.form_style;
        for part in &spec.parts {
            match part {
                FormPart::Position => {
                    r.i64().map_err(error)?;
                }
                FormPart::Int => {
                    r.i32().map_err(error)?;
                }
                FormPart::OptionalText => match r.u8().map_err(error)? {
                    0 => (),
                    1 => {
                        let msg = clean(&read_display(&mut r, &Scalar::Text)?, 128);
                        blocked = Some(if msg.is_empty() {
                            "服务端未允许编辑".into()
                        } else {
                            msg
                        });
                    }
                    _ => return Err("invalid form permission flag".into()),
                },
                FormPart::Options => {
                    let count = r.count(spec.variants.len()).map_err(error)?;
                    for _ in 0..count {
                        let id = r.varint().map_err(error)?;
                        let name = spec.variants.get(id as usize).ok_or("unknown option")?;
                        if choices.iter().any(|(i, _)| *i == id) {
                            return Err("duplicate option".into());
                        }
                        choices.push((id, name.replace('_', " ")));
                    }
                }
                FormPart::Record => {
                    for (i, f) in spec.fields.iter().enumerate() {
                        if i == spec.key && f.format == Scalar::Uuid {
                            key = Some(r.uuid().map_err(error)?);
                        } else if Some(i) == spec.option && f.format == Scalar::VarInt {
                            let id = r.varint().map_err(error)?;
                            if id as usize >= spec.variants.len() {
                                return Err("invalid initial option".into());
                            }
                            ordinal = Some(id);
                        } else {
                            let s = read_display(&mut r, &f.format)?;
                            if i == spec.text {
                                initial = Some(s);
                            } else if Some(i) == style.secondary {
                                detail = clean(&s, 64);
                            }
                        }
                    }
                }
            }
        }
        if r.remaining() != 0 || ordinal.is_some() != spec.option.is_some() {
            return Err("inconsistent form data".into());
        }
        let selected = choices.iter().position(|(id, _)| Some(*id) == ordinal);
        if ordinal.is_some() && choices.is_empty() && blocked.is_none() {
            blocked = Some("服务端未提供可用选项".into());
        }
        let initial = initial.ok_or("missing text field")?;
        let mut field = EditBox::new(10., 40., 210., 20.);
        field.edit.max_length = spec.limit as usize;
        field.set_value(&clean(&initial, spec.limit as usize));
        if field.value != initial && blocked.is_none() {
            blocked = Some("原始文本超出可安全编辑的范围".into());
        }
        field.message = style.role.label().into();
        field.editable = blocked.is_none();
        field.focused = field.editable;
        let buttons = style.style == OptionStyle::Buttons
            && (2..=3).contains(&choices.len())
            && choices.iter().all(|(_, name)| name.len() <= 10);
        Ok(Self {
            output: spec.output.clone(),
            close_after_send: spec.close_after_send,
            channel: spec.channel.clone(),
            field,
            key: key.ok_or("missing record key")?,
            label: style.role.label(),
            option_label: style.option_role.label(),
            detail,
            blocked,
            choices,
            selected,
            buttons,
            has_option: ordinal.is_some(),
            submitted: false,
            cancel: false,
        })
    }

    fn savable(&self, available: bool) -> bool {
        available
            && self.blocked.is_none()
            && !self.submitted
            && !self.cancel
            && (!self.has_option || self.selected.is_some())
            && self.field.value == clean(&self.field.value, self.field.max_length)
            && self.field.value.encode_utf16().count() <= self.field.max_length
    }

    pub(super) fn press(
        &mut self,
        x: i32,
        y: i32,
        right: bool,
        available: bool,
    ) -> Option<CustomPayload> {
        if right || self.cancel {
            return None;
        }
        if (164..186).contains(&y) && (10..111).contains(&x) {
            self.cancel = true;
            self.field.focused = false;
            return None;
        }
        if self.submitted {
            return None;
        }
        self.field.focused = self.field.editable && (10..220).contains(&x) && (40..60).contains(&y);
        if (87..109).contains(&y)
            && (10..220).contains(&x)
            && !self.choices.is_empty()
            && self.blocked.is_none()
        {
            let n = self.choices.len();
            self.selected = Some(if self.buttons {
                (x - 10) as usize / (210 / n)
            } else {
                self.selected.map_or(0, |i| (i + 1) % n)
            });
        }
        if !(164..186).contains(&y) {
            return None;
        }
        if !(119..220).contains(&x) || !self.savable(available) {
            return None;
        }
        let mut w = Writer::new();
        for value in &self.output {
            match value {
                FormValue::Key => w.uuid(self.key),
                FormValue::Text => w.string(&self.field.value),
                FormValue::Option => w.varint(self.choices.get(self.selected?)?.0),
            }
        }
        self.submitted = true;
        self.field.editable = false;
        Some(CustomPayload {
            channel: self.channel.clone(),
            data: w.data,
        })
    }

    pub(super) fn render(&self, available: bool, draws: &mut Vec<Draw>, labels: &mut Vec<Label>) {
        draws.clear();
        labels.clear();
        let mut fill = |x, y, w, h, color| draws.push(Draw::Fill { x, y, w, h, color });
        fill(0, 0, 230, 196, 0xff21232b);
        fill(1, 1, 228, 194, 0xffd9dce2);
        labels.push(Label::new(10, 25, 150, self.label.into(), 0x303846));
        labels.push(Label::new(
            158,
            25,
            62,
            format!(
                "{}/{}",
                self.field.value.encode_utf16().count(),
                self.field.max_length
            ),
            0x495368,
        ));
        if self.has_option {
            labels.push(Label::new(
                10,
                72,
                210,
                if self.buttons
                    || (self.choices.len() <= 1 && self.selected.is_some())
                    || self.blocked.is_some()
                {
                    self.option_label.into()
                } else {
                    format!("{} · 点击切换", self.option_label)
                },
                0x303846,
            ));
            let n = if self.buttons { self.choices.len() } else { 1 };
            let width = 210 / n as i32;
            for i in 0..n {
                let x = 10 + i as i32 * width;
                let index = if self.buttons { Some(i) } else { self.selected };
                let name = index
                    .and_then(|j| self.choices.get(j))
                    .map_or("请选择", |(_, name)| name.as_str());
                let active = index.is_some() && index == self.selected;
                fill(
                    x,
                    87,
                    width - 1,
                    22,
                    if active { 0xff345c85 } else { 0xff535b68 },
                );
                labels.push(Label::new(x + 5, 94, width - 10, name.into(), 0xffffff));
            }
        }
        labels.push(Label::new(10, 116, 210, self.detail.clone(), 0x495368));
        let notice = if let Some(reason) = &self.blocked {
            reason.as_str()
        } else if self.submitted {
            "已提交，等待服务器响应"
        } else if !available {
            "服务器未声明提交通道"
        } else if self.has_option && self.selected.is_none() {
            "请先选择一个可用选项"
        } else if !self.savable(available) {
            "请移除无效字符"
        } else {
            ""
        };
        labels.push(Label::new(10, 138, 210, notice.into(), 0x873622));
        fill(10, 164, 101, 22, 0xff535b68);
        fill(
            119,
            164,
            101,
            22,
            if self.savable(available) {
                0xff326447
            } else {
                0xff91959c
            },
        );
        labels.push(Label::new(
            48,
            171,
            60,
            (if self.submitted { "关闭" } else { "取消" }).into(),
            0xffffff,
        ));
        labels.push(Label::new(156, 171, 60, "保存".into(), 0xffffff));
    }
}

impl Layout {
    pub fn form_field(&self) -> Option<&EditBox> {
        Some(&self.form.as_ref()?.field)
    }
    pub fn form_should_close(&self) -> bool {
        self.form
            .as_ref()
            .is_some_and(|f| f.cancel || (f.submitted && f.close_after_send))
    }
}

impl Session {
    pub fn edit_form(&mut self, window: i32, edit: impl FnOnce(&mut EditBox)) {
        if self.opening {
            return;
        }
        let Some(layout) = self.active.as_mut().filter(|l| l.window == window) else {
            return;
        };
        let Some(form) = layout.form.as_mut() else {
            return;
        };
        if form.field.focused && form.field.editable && !form.submitted && !form.cancel {
            edit(&mut form.field);
            layout.refresh_controls(&self.allowed);
        }
    }
}
