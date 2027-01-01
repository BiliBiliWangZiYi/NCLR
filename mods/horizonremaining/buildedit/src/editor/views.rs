//! Named camera spots, each a tab over the world. A pinned place is taken again on every visit;
//! without one a view remembers where it was left. A pinned world is gone to, from any dimension.
use super::camera::Camera;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize, Debug)]
pub struct Spot {
    pub pos: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
}
impl Spot {
    pub fn of(c: &Camera) -> Self {
        Self { pos: c.pos, yaw: c.yaw, pitch: c.pitch }
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct View {
    pub id: u32,
    pub name: String,
    pub spot: Option<Spot>,
    pub dimension: String,
    pub pin_world: bool,
    pub pin_place: bool,
}
pub struct Views {
    pub all: Vec<View>,
    pub now: u32,
}
impl Default for Views {
    fn default() -> Self {
        Self { all: vec![Self::new_view(0, "Main view".into(), None, "")], now: 0 }
    }
}
/// Where a view takes the camera.
#[derive(Debug, PartialEq)]
pub struct Go {
    pub spot: Option<Spot>,
    /// Another dimension than the one left.
    pub dimension: Option<String>,
}
impl Views {
    fn new_view(id: u32, name: String, spot: Option<Spot>, dimension: &str) -> View {
        View { id, name, spot, dimension: dimension.into(), pin_world: false, pin_place: false }
    }
    pub fn get(&self, id: u32) -> Option<&View> {
        self.all.iter().find(|v| v.id == id)
    }
    pub fn get_mut(&mut self, id: u32) -> Option<&mut View> {
        self.all.iter_mut().find(|v| v.id == id)
    }
    /// A new view of the same spot; its id.
    pub fn add(&mut self, spot: Spot, dimension: &str) -> u32 {
        let id = self.all.iter().map(|v| v.id).max().unwrap_or(0) + 1;
        self.all.push(Self::new_view(id, format!("View {}", self.all.len() + 1), Some(spot), dimension));
        id
    }
    pub fn remove(&mut self, id: u32) {
        if self.all.len() > 1 {
            self.all.retain(|v| v.id != id);
        }
    }
    /// Leaves the current view for `id`.
    pub fn change(&mut self, id: u32, spot: Spot, dimension: &str) -> Go {
        self.leave(spot, dimension);
        self.now = id;
        let Some(v) = self.get(id) else { return Go { spot: None, dimension: None } };
        let other = v.dimension != dimension && !v.dimension.is_empty();
        // Without a pinned world the view stays in this one: its old place means nothing here.
        let spot = v.spot.filter(|_| !other || v.pin_world);
        Go { spot, dimension: (other && v.pin_world).then(|| v.dimension.clone()) }
    }
    /// Remembers where the current view is.
    pub fn leave(&mut self, spot: Spot, dimension: &str) {
        let now = self.now;
        if let Some(v) = self.get_mut(now) {
            if !v.pin_place {
                v.spot = Some(spot);
            }
            if !v.pin_world {
                v.dimension = dimension.into();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn views_remember_and_pin() {
        let at = |x: f64| Spot { pos: [x, 0.0, 0.0], ..Default::default() };
        let mut v = Views::default();
        let b = v.add(at(1.0), "over");
        assert_eq!(v.change(b, at(5.0), "over"), Go { spot: Some(at(1.0)), dimension: None });
        v.get_mut(b).unwrap().pin_place = true;
        assert_eq!(v.change(0, at(9.0), "over").spot, Some(at(5.0)));
        assert_eq!(v.change(b, at(6.0), "over").spot, Some(at(1.0)));
        // Another dimension: only a pinned world goes back to it.
        assert_eq!(v.change(0, at(9.0), "nether"), Go { spot: None, dimension: None });
        v.get_mut(b).unwrap().pin_world = true;
        v.get_mut(b).unwrap().dimension = "over".into();
        assert_eq!(v.change(b, at(2.0), "nether"), Go { spot: Some(at(1.0)), dimension: Some("over".into()) });
    }
}
