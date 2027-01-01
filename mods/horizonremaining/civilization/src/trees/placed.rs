//! Persist only player-built logs, scoped to the owning chunk. The change
//! listener runs inside a level write; commit the marks once that write ends.
use super::*;
use std::collections::BTreeSet;

type Marks = BTreeSet<i32>;
static PLACED: AttachmentType<Marks> = AttachmentType {
    namespace: "civilization",
    name: "placed_logs",
    default: Marks::new,
    copy_on_death: false,
    sync: true,
    codec: Some(AttachmentCodec {
        encode: |marks| {
            let mut data = Compound::default();
            data.insert(
                "logs".into(),
                Tag::IntArray(marks.iter().copied().collect()),
            );
            Ok(data)
        },
        decode: |data| {
            for (key, value) in data {
                if key.to_string_lossy() == "logs"
                    && let Tag::IntArray(values) = value
                {
                    return Ok(values.iter().copied().collect());
                }
            }
            Err(AttachmentError::Decode)
        },
    }),
};

fn chunk([x, _, z]: Pos) -> [i32; 2] {
    [x >> 4, z >> 4]
}
fn local([x, y, z]: Pos) -> i32 {
    (y << 8) | ((z & 15) << 4) | (x & 15)
}

struct Change {
    level: LevelKey,
    pos: Pos,
    placed: bool,
}
static CHANGES: Mutex<Vec<Change>> = Mutex::new(Vec::new());
pub fn changed(l: &dyn LevelHost, e: &BlockChangedByEvent) {
    if e.old.block() == e.new.block() {
        return;
    }
    let old = l.state_block(e.old).and_then(species);
    let new = l.state_block(e.new).and_then(species);
    if old == new {
        return;
    } // Includes stripping, which preserves the mark.
    let placed = new.is_some() && matches!(e.cause, BlockChangeCause::Player { .. });
    if !placed && old.is_none() {
        return;
    }
    CHANGES.lock().unwrap().push(Change {
        level: e.dimension.key(),
        pos: [e.pos.x, e.pos.y, e.pos.z],
        placed,
    });
}

pub fn commit(h: &mut dyn ServerHost, level: LevelRef) {
    if CHANGES.lock().unwrap().is_empty() {
        return;
    }
    let Some(id) = level.dimension().id(h) else {
        return;
    };
    let mut groups = HashMap::<_, Vec<_>>::new();
    for change in CHANGES
        .lock()
        .unwrap()
        .extract_if(.., |c| c.level.id() == id)
    {
        groups.entry(chunk(change.pos)).or_default().push(change);
    }
    for (pos, changes) in groups {
        let holder = Holder::Chunk(pos);
        let store = h.attachments();
        let Ok(current) = PLACED.get_existing(store, holder) else {
            continue;
        };
        let mut marks = current.unwrap_or_default();
        let mut dirty = false;
        for change in changes {
            let k = local(change.pos);
            dirty |= if change.placed {
                marks.insert(k)
            } else {
                marks.remove(&k)
            };
        }
        if dirty {
            if marks.is_empty() {
                let _ = PLACED.remove(store, holder);
            } else {
                let _ = PLACED.set(store, holder, marks);
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Index(HashMap<[i32; 2], Marks>);
impl Index {
    pub(super) fn contains(&mut self, h: &mut dyn Host, pos: Pos) -> bool {
        self.0
            .entry(chunk(pos))
            .or_insert_with(|| {
                PLACED
                    .get_existing(h.attachments(), Holder::Chunk(chunk(pos)))
                    .ok()
                    .flatten()
                    .unwrap_or_default()
            })
            .contains(&local(pos))
    }
}
pub fn reset() {
    CHANGES.lock().unwrap().clear();
}

#[test]
fn round_trip_negative_and_positive_positions() {
    assert_eq!(chunk([-1, -21, -17]), [-1, -2]);
    let marks = Marks::from([
        local([-1, -21, -17]),
        local([-1, 255, -17]),
        local([-2, -21, -17]),
    ]);
    assert_eq!(marks.len(), 3);
    let codec = PLACED.codec.as_ref().unwrap();
    let data = (codec.encode)(&marks).unwrap();
    assert_eq!((codec.decode)(&data).unwrap(), marks);
}
