//! One button on one physical mouse. Handlers and polling share this state.
use std::cell::Cell;

#[derive(Default)]
pub(super) struct ButtonState {
    down: Cell<bool>,
    mismatch: Cell<bool>,
}

impl ButtonState {
    /// A callback is immediate, including a tap completed between frames.
    pub(super) fn edge(&self, down: bool) -> bool {
        self.mismatch.set(false);
        self.down.replace(down) != down
    }

    /// Wait one frame for an in-flight callback before repairing either edge.
    pub(super) fn poll(&self, down: bool) -> bool {
        let mismatch = self.down.get() != down;
        let previous = self.mismatch.replace(mismatch);
        mismatch && previous && self.edge(down)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callback_between_samples_only_clicks_once() {
        let button = ButtonState::default();
        assert!(!button.poll(true));
        assert!(button.edge(true));
        assert!(!button.poll(true));
        assert!(button.edge(false));
        assert!(!button.poll(false));
        assert!(button.edge(true));
        assert!(button.edge(false));
    }

    #[test]
    fn lost_edges_recover_once_and_allow_another_press() {
        let button = ButtonState::default();
        for down in [true, false, true, false] {
            assert!(!button.poll(down));
            assert!(button.poll(down));
            assert!(!button.edge(down));
            assert!(!button.poll(down));
        }
    }

    #[test]
    fn transient_mismatch_does_not_end_a_drag() {
        let button = ButtonState::default();
        assert!(button.edge(true));
        assert!(!button.poll(false));
        assert!(!button.poll(true));
        assert!(!button.poll(false));
        assert!(button.edge(false));
        assert!(!button.edge(false));
    }
}
