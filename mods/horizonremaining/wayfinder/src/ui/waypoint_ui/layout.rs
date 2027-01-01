//! Layout structs and viewport-safe responsive geometry for the waypoint browser/editor screen.

pub(super) struct Layout {
    pub card: [f32; 4],
    pub header_h: f32,
    pub close_btn: [f32; 4],
    pub divider_x: f32,
    pub left: [f32; 4],
    pub right: [f32; 4],
    pub prev_set: [f32; 4],
    pub new_set: [f32; 4],
    pub rename_set: [f32; 4],
    pub delete_set: [f32; 4],
    pub next_set: [f32; 4],
    pub filter: [f32; 4],
    pub filter_clear_btn: [f32; 4],
    pub sort_btn: [f32; 4],
    pub list: [f32; 4],
    pub btn_new: [f32; 4],
    pub btn_delete: [f32; 4],
    pub btn_teleport: [f32; 4],
    pub btn_settings: [f32; 4],
    pub btn_back: [f32; 4],
    pub btn_share: [f32; 4],
}

pub(super) const ROW_H: f32 = 18.0;
pub(super) const TEXT_FIELDS: usize = 6;

pub(super) fn layout(sw: f32, sh: f32) -> Layout {
    let margin_x = if sw < 460.0 { 6.0 } else { 14.0 };
    let margin_y = if sh < 280.0 { 6.0 } else { 14.0 };
    let max_w = (sw - margin_x * 2.0).max(200.0);
    let max_h = (sh - margin_y * 2.0).max(160.0);
    let card_w = (sw * 0.86).min(780.0).min(max_w).max(480.0_f32.min(max_w));
    let card_h = (sh * 0.86).min(450.0).min(max_h).max(300.0_f32.min(max_h));
    let card_x = ((sw - card_w) * 0.5).floor().max(0.0);
    let card_y = ((sh - card_h) * 0.5).floor().max(0.0);
    let card = [card_x, card_y, card_w, card_h];

    let compact = card_h < 280.0;
    let header_h = if compact { 18.0 } else { 22.0 };
    let close_sz = if compact { 14.0 } else { 16.0 };
    let close_btn = [
        card_x + card_w - close_sz - 4.0,
        card_y + ((header_h - close_sz) * 0.5).floor().max(2.0),
        close_sz,
        close_sz,
    ];

    let body_y = card_y + header_h + 2.0;
    let body_h = (card_h - header_h - 4.0).max(100.0);
    let inner_w = (card_w - 4.0).max(180.0);
    let left_w = (inner_w * 0.44).round().max(132.0).min(inner_w * 0.50);
    let left = [card_x + 2.0, body_y, left_w, body_h];
    let divider_x = left[0] + left_w;
    let right_x = divider_x + 2.0;
    let right_w = (card_x + card_w - 2.0 - right_x).max(140.0);
    let right = [right_x, body_y, right_w, body_h];

    let pad = if compact { 6.0 } else { 8.0 };
    let row_h = if compact { 16.0 } else { 18.0 };
    let bar_y = left[1] + pad;
    let inner_l_w = (left_w - pad * 2.0).max(100.0);
    let btn_sm = if left_w < 170.0 { 14.0 } else { 16.0 };
    let nav_w = if left_w < 170.0 { 16.0 } else { 18.0 };
    let b_gap = if left_w < 170.0 { 1.0 } else { 2.0 };
    let prev_set = [left[0] + pad, bar_y, nav_w, row_h];
    let new_set = [prev_set[0] + nav_w + b_gap, bar_y, btn_sm, row_h];
    let rename_set = [new_set[0] + btn_sm + b_gap, bar_y, btn_sm, row_h];
    let delete_set = [rename_set[0] + btn_sm + b_gap, bar_y, btn_sm, row_h];
    let next_set = [left[0] + left_w - pad - nav_w, bar_y, nav_w, row_h];

    let filter_y = bar_y + row_h + 4.0;
    let sort_w = if left_w < 170.0 {
        46.0
    } else if left_w < 230.0 {
        54.0
    } else {
        64.0
    };
    let filter_w = (inner_l_w - sort_w - 4.0).max(40.0);
    let filter = [left[0] + pad, filter_y, filter_w, row_h];
    let clear_sz = (row_h - 4.0).max(10.0);
    let filter_clear_btn = [
        filter[0] + filter[2] - clear_sz - 2.0,
        filter[1] + ((filter[3] - clear_sz) * 0.5).floor(),
        clear_sz,
        clear_sz,
    ];
    let sort_btn = [left[0] + left_w - pad - sort_w, filter_y, sort_w, row_h];

    let btn_step = row_h + 3.0;
    let bottom_pad = pad;
    let row2_y = left[1] + left[3] - row_h - bottom_pad;
    let row1_y = row2_y - btn_step;
    let list_top = filter_y + row_h + 4.0;
    let list_bottom = row1_y - 4.0;
    let list = [
        left[0] + pad,
        list_top,
        inner_l_w,
        (list_bottom - list_top).max(20.0),
    ];

    let gap = if left_w < 170.0 { 3.0 } else { 4.0 };
    let bw = ((inner_l_w - gap * 2.0) / 3.0).max(32.0);
    let bx = |i: usize| left[0] + pad + i as f32 * (bw + gap);
    Layout {
        card,
        header_h,
        close_btn,
        divider_x,
        left,
        right,
        prev_set,
        new_set,
        rename_set,
        delete_set,
        next_set,
        filter,
        filter_clear_btn,
        sort_btn,
        list,
        btn_new: [bx(0), row1_y, bw, row_h],
        btn_delete: [bx(1), row1_y, bw, row_h],
        btn_teleport: [bx(2), row1_y, bw, row_h],
        btn_settings: [bx(0), row2_y, bw, row_h],
        btn_back: [bx(1), row2_y, bw, row_h],
        btn_share: [bx(2), row2_y, bw, row_h],
    }
}

pub(super) struct ModelEditRects {
    #[allow(dead_code)]
    pub label_w: f32,
    pub field_h: f32,
    pub ctrl_h: f32,
    pub action_h: f32,
    pub fields: Vec<([f32; 4], usize)>,
    pub y_field: [f32; 4],
    pub tilde_btn: [f32; 4],
    pub color_swatches: [[f32; 4]; 16],
    pub color_label_y: f32,
    pub visibility: [f32; 4],
    pub disabled: [f32; 4],
    pub rotate: [f32; 4],
    pub error_y: f32,
}

pub(super) fn set_rename_field_rect(l: &Layout) -> [f32; 4] {
    [
        l.delete_set[0] + l.delete_set[2] + 3.0,
        l.prev_set[1],
        (l.next_set[0] - (l.delete_set[0] + l.delete_set[2]) - 6.0).max(24.0),
        l.prev_set[3],
    ]
}

pub(super) fn details_action_rects(l: &Layout, compact: bool) -> ([f32; 4], [f32; 4], [f32; 4]) {
    let pad = if compact { 6.0 } else { 10.0 };
    let rx = l.right[0] + pad;
    let rw = (l.right[2] - pad * 2.0).max(96.0);
    let y = l.right[1] + if compact { 68.0 } else { 88.0 };
    let h = if compact { 16.0 } else { 18.0 };
    let gap = 4.0;
    let bw = ((rw - gap * 2.0) / 3.0).clamp(38.0, 96.0);
    (
        [rx, y, bw, h],
        [rx + bw + gap, y, bw, h],
        [rx + (bw + gap) * 2.0, y, bw, h],
    )
}

pub(super) fn edit_action_rects(l: &Layout, has_error: bool) -> ([f32; 4], [f32; 4], [f32; 4]) {
    let rects = model_edit_rects(l);
    let compact = l.right[3] < 280.0;
    let pad = if compact { 6.0 } else { 10.0 };
    let rx = l.right[0] + pad;
    let rw = (l.right[2] - pad * 2.0).max(96.0);
    let err_shift = if has_error {
        if compact { 10.0 } else { 13.0 }
    } else {
        0.0
    };
    let max_y = (l.right[1] + l.right[3] - rects.action_h - pad).max(l.right[1]);
    let desired_y = rects.rotate[1] + rects.ctrl_h + (if compact { 5.0 } else { 10.0 }) + err_shift;
    let y = desired_y.min(max_y);
    let gap = if compact { 4.0 } else { 6.0 };
    let bw = ((rw - gap * 2.0) / 3.0).clamp(36.0, 88.0);
    (
        [rx, y, bw, rects.action_h],
        [rx + bw + gap, y, bw, rects.action_h],
        [rx + (bw + gap) * 2.0, y, bw, rects.action_h],
    )
}

pub(super) fn model_edit_rects(l: &Layout) -> ModelEditRects {
    let compact = l.right[3] < 280.0;
    let pad = if compact { 6.0 } else { 10.0 };
    let rx = l.right[0] + pad;
    let rw = (l.right[2] - pad * 2.0).max(96.0);
    let label_w = if rw < 210.0 { 42.0 } else { 58.0 };
    let field_w = (rw - label_w).max(56.0);
    let field_h = if compact { 13.0 } else { 18.0 };
    let ctrl_h = if compact { 14.0 } else { 18.0 };
    let action_h = if compact { 16.0 } else { 18.0 };
    let row_step = if compact { 15.0 } else { 22.0 };
    let start_y = l.right[1] + if compact { 15.0 } else { 24.0 };
    let mut fields = Vec::with_capacity(TEXT_FIELDS);
    for i in 0..TEXT_FIELDS {
        let y = start_y + i as f32 * row_step;
        fields.push(([rx + label_w, y, field_w, field_h], i));
    }
    let y_row = fields[3].0;
    let tilde_w = 20.0;
    let y_w = (y_row[2] - tilde_w - 4.0).max(24.0);
    let y_field = [y_row[0], y_row[1], y_w, field_h];
    let tilde_btn = [y_row[0] + y_w + 4.0, y_row[1], tilde_w, field_h];

    let color_y = fields[TEXT_FIELDS - 1].0[1] + field_h + if compact { 4.0 } else { 7.0 };
    let sw_gap = if compact { 2.0 } else { 3.0 };
    let sw_w = ((field_w - sw_gap * 7.0) / 8.0).floor().clamp(10.0, 22.0);
    let sw_h = if compact { 10.0 } else { 14.0 };
    let mut color_swatches = [[0.0f32; 4]; 16];
    for (idx, slot) in color_swatches.iter_mut().enumerate() {
        let col = (idx % 8) as f32;
        let row = (idx / 8) as f32;
        *slot = [
            rx + label_w + col * (sw_w + sw_gap),
            color_y + row * (sw_h + sw_gap),
            sw_w,
            sw_h,
        ];
    }
    let color_bottom = color_y + sw_h * 2.0 + sw_gap;
    let ctrl_y1 = color_bottom + if compact { 4.0 } else { 8.0 };
    let half_w = ((field_w - 4.0) * 0.5).floor().max(26.0);
    let vis_btn = [rx + label_w, ctrl_y1, half_w, ctrl_h];
    let dis_btn = [
        rx + label_w + half_w + 4.0,
        ctrl_y1,
        (field_w - half_w - 4.0).max(26.0),
        ctrl_h,
    ];
    let rot_y = ctrl_y1 + ctrl_h + if compact { 3.0 } else { 5.0 };
    let rot_btn = [rx + label_w, rot_y, field_w.min(210.0), ctrl_h];
    let error_y = rot_y + ctrl_h + 2.0;
    ModelEditRects {
        label_w,
        field_h,
        ctrl_h,
        action_h,
        fields,
        y_field,
        tilde_btn,
        color_swatches,
        color_label_y: color_y,
        visibility: vis_btn,
        disabled: dis_btn,
        rotate: rot_btn,
        error_y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_action_rects_fit_narrow_screen_and_shift_on_error() {
        for (sw, sh) in [
            (320.0, 240.0),
            (427.0, 240.0),
            (480.0, 270.0),
            (640.0, 360.0),
            (960.0, 540.0),
            (1280.0, 720.0),
        ] {
            let l = layout(sw, sh);
            assert!(
                l.card[0] >= 0.0 && l.card[1] >= 0.0,
                "card negative origin on {sw}x{sh}: {:?}",
                l.card
            );
            assert!(
                l.card[0] + l.card[2] <= sw + 0.01 && l.card[1] + l.card[3] <= sh + 0.01,
                "card overflows screen on {sw}x{sh}: {:?}",
                l.card
            );
            assert!(
                l.left[0] >= l.card[0] && l.right[0] + l.right[2] <= l.card[0] + l.card[2],
                "panes overflow card on {sw}x{sh}"
            );
            let rects = model_edit_rects(&l);
            let (save0, cancel0, del0) = edit_action_rects(&l, false);
            let (save1, _, del1) = edit_action_rects(&l, true);
            assert!(save1[1] > save0[1], "error must shift actions on {sw}x{sh}");
            assert!(save0[0] >= l.right[0]);
            assert!(cancel0[0] >= save0[0] + save0[2]);
            assert!(
                del0[0] + del0[2] <= l.right[0] + l.right[2] + 0.01,
                "delete X overflowed on {sw}x{sh}: {del0:?} vs {:?}",
                l.right
            );
            assert!(
                del1[1] + del1[3] <= l.right[1] + l.right[3] + 0.01,
                "actions Y overflowed on {sw}x{sh}: {del1:?} vs {:?}",
                l.right
            );
            let last_sw = rects.color_swatches[15];
            assert!(
                last_sw[0] + last_sw[2] <= l.right[0] + l.right[2] + 0.01,
                "swatches overflowed X on {sw}x{sh}: {last_sw:?} vs {:?}",
                l.right
            );
            assert!(
                rects.rotate[0] + rects.rotate[2] <= l.right[0] + l.right[2] + 0.01,
                "rotate X overflowed on {sw}x{sh}"
            );
            assert!(
                rects.visibility[0] + rects.visibility[2] <= rects.disabled[0] + 0.01,
                "visibility/disabled overlap on {sw}x{sh}"
            );
            assert!(
                rects.disabled[0] + rects.disabled[2] <= l.right[0] + l.right[2] + 0.01,
                "disabled X overflowed on {sw}x{sh}"
            );
            let (d_edit, d_tp, d_share) = details_action_rects(&l, l.card[3] < 280.0);
            assert!(
                d_edit[0] + d_edit[2] <= d_tp[0] + 0.01
                    && d_tp[0] + d_tp[2] <= d_share[0] + 0.01
                    && d_share[0] + d_share[2] <= l.right[0] + l.right[2] + 0.01,
                "details actions overflowed on {sw}x{sh}"
            );
        }
    }
}
