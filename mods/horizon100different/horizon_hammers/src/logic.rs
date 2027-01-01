pub(crate) type Pos = [i32; 3];

pub(crate) fn direction([yaw, pitch]: [f32; 2]) -> (usize, i32) {
    let (sin_yaw, cos_yaw) = yaw.to_radians().sin_cos();
    let (sin_pitch, cos_pitch) = pitch.to_radians().sin_cos();
    let look = [-sin_yaw * cos_pitch, -sin_pitch, cos_yaw * cos_pitch];
    let axis = (0..3).max_by(|&a, &b| look[a].abs().total_cmp(&look[b].abs())).unwrap();
    (axis, if look[axis] < 0.0 { -1 } else { 1 })
}

pub(crate) fn positions(origin: Pos, axis: usize, sign: i32, radius: i32, depth: i32) -> Vec<Pos> {
    let mut result = Vec::new();
    for layer in 0..depth {
        for a in -radius..=radius {
            for b in -radius..=radius {
                let mut pos = origin;
                pos[axis] += layer * sign;
                if radius == 2 && axis != 1 {
                    pos[1] += 1;
                }
                pos[(axis + 1) % 3] += a;
                pos[(axis + 2) % 3] += b;
                if pos != origin {
                    result.push(pos);
                }
            }
        }
    }
    result.sort_by_key(|pos| {
        let layer = pos[axis].abs_diff(origin[axis]);
        let lateral = pos[(axis + 1) % 3].abs_diff(origin[(axis + 1) % 3])
            + pos[(axis + 2) % 3].abs_diff(origin[(axis + 2) % 3]);
        (layer, lateral, *pos)
    });
    result
}

pub(crate) fn face_direction(face: Pos) -> Option<(usize, i32)> {
    let (axis, sign) = face.into_iter().enumerate().find(|&(_, value)| value.abs() == 1)?;
    Some((axis, -sign))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn all_tiers_have_expected_volume_on_all_faces() {
        for (radius, depth) in [(1_i32, 1), (1, 3), (2, 1), (2, 3), (2, 5)] {
            for axis in 0..3 {
                for sign in [-1, 1] {
                    let origin = [12, 64, -10];
                    let points = positions(origin, axis, sign, radius, depth);
                    assert_eq!(points.len() as i32, (2 * radius + 1).pow(2) * depth - 1);
                    assert_eq!(points.iter().collect::<HashSet<_>>().len(), points.len());
                    assert!(points.iter().all(|pos| {
                        pos != &origin && (0..depth).contains(&((pos[axis] - origin[axis]) * sign))
                    }));
                }
            }
        }
    }

    #[test]
    fn wide_wall_is_one_block_higher() {
        let points = positions([0, 0, 0], 2, 1, 2, 1);
        assert_eq!(points.iter().map(|pos| pos[1]).min(), Some(-1));
        assert_eq!(points.iter().map(|pos| pos[1]).max(), Some(3));
    }

    #[test]
    fn face_points_into_block() {
        assert_eq!(face_direction([0, 1, 0]), Some((1, -1)));
        assert_eq!(face_direction([0, -1, 0]), Some((1, 1)));
        assert_eq!(face_direction([1, 0, 0]), Some((0, -1)));
    }
}
