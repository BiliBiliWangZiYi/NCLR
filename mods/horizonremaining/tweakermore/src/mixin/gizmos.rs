// disableF3BEntityFacingVector, disableF3BEntityFacingVectorAsArrow, f3BEntityFacingVectorLength and
// f3GSimplify on the frame's finished lines: a facing vector is a blue line and the four of its tip.
fn tm_gizmos(mut g: Gizmos) -> Gizmos {
    use horizon_client::gizmos::{BLUE, CELL_BORDER, CHUNK_YELLOW};
    use mod_tweakermore::flags::{modified, on};
    let (none, no_arrow, length) = (
        on("disableF3BEntityFacingVector"),
        on("disableF3BEntityFacingVectorAsArrow"),
        modified("f3BEntityFacingVectorLength"),
    );
    if none || no_arrow || length.is_some() {
        let lines = std::mem::take(&mut g.lines);
        let mut at = 0;
        while at < lines.len() {
            if lines[at].color != BLUE || at + 5 > lines.len() {
                g.lines.push(lines[at].clone());
                at += 1;
                continue;
            }
            let (start, mut end, width) = (lines[at].start, lines[at].end, lines[at].width);
            at += 5;
            if none {
                continue;
            }
            if let Some(length) = length {
                end = std::array::from_fn(|i| start[i] + (end[i] - start[i]) / 2.0 * length.max(0.0));
            }
            if no_arrow {
                g.line(start, end, BLUE, width);
            } else if start != end {
                g.arrow(start, end, BLUE, width);
            }
        }
    }
    if on("f3GSimplify") {
        g.lines.retain(|l| l.width != 1.0 || l.color != CELL_BORDER && l.color != CHUNK_YELLOW);
    }
    g
}
