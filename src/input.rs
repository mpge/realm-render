use std::{collections::HashSet, hash::Hash};

use winit::{
    event::{ElementState, Ime, MouseScrollDelta, WindowEvent},
    keyboard::PhysicalKey,
};

use crate::{Camera2d, KeyCode, MouseButton, Vec2};

struct Buttons<T> {
    down: HashSet<T>,
    pressed: HashSet<T>,
    released: HashSet<T>,
}

impl<T> Default for Buttons<T> {
    fn default() -> Self {
        Self {
            down: HashSet::new(),
            pressed: HashSet::new(),
            released: HashSet::new(),
        }
    }
}

impl<T: Copy + Eq + Hash> Buttons<T> {
    fn transition(&mut self, button: T, state: ElementState) -> bool {
        match state {
            ElementState::Pressed if self.down.insert(button) => {
                self.pressed.insert(button);
                true
            }
            ElementState::Released if self.down.remove(&button) => {
                self.released.insert(button);
                true
            }
            _ => false,
        }
    }

    fn release_all(&mut self) {
        self.released.extend(self.down.drain());
    }

    fn end_update(&mut self) {
        self.pressed.clear();
        self.released.clear();
    }
}

/// A mouse press and the cursor position at the time it occurred.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Click {
    /// The button pressed.
    pub button: MouseButton,
    /// Physical pixels from the top left, when the cursor position was known.
    pub position: Option<Vec2>,
}

/// Held input and accumulated events since the previous game update.
#[derive(Default)]
pub struct Input {
    keys: Buttons<KeyCode>,
    mouse: Buttons<MouseButton>,
    cursor: Option<Vec2>,
    clicks: Vec<Click>,
    scroll_lines: Vec2,
    scroll_pixels: Vec2,
    text: String,
}

impl Input {
    /// Whether a physical key is held.
    pub fn key_down(&self, key: KeyCode) -> bool {
        self.keys.down.contains(&key)
    }

    /// Whether a physical key transitioned to down during this update.
    pub fn key_pressed(&self, key: KeyCode) -> bool {
        self.keys.pressed.contains(&key)
    }

    /// Whether a physical key transitioned to up during this update.
    pub fn key_released(&self, key: KeyCode) -> bool {
        self.keys.released.contains(&key)
    }

    /// Whether a mouse button is held.
    pub fn mouse_down(&self, button: MouseButton) -> bool {
        self.mouse.down.contains(&button)
    }

    /// Whether a mouse button transitioned to down during this update.
    pub fn mouse_pressed(&self, button: MouseButton) -> bool {
        self.mouse.pressed.contains(&button)
    }

    /// Whether a mouse button transitioned to up during this update.
    pub fn mouse_released(&self, button: MouseButton) -> bool {
        self.mouse.released.contains(&button)
    }

    /// Last known cursor position inside the window, in physical pixels.
    pub fn mouse_screen(&self) -> Option<Vec2> {
        self.cursor
    }

    /// Last known cursor position in world units under the supplied camera.
    pub fn mouse_world(&self, camera: &Camera2d) -> Option<Vec2> {
        self.cursor.map(|p| camera.screen_to_world(p))
    }

    /// Mouse presses in event order, including multiple presses of the same button.
    pub fn clicks(&self) -> &[Click] {
        &self.clicks
    }

    /// Total horizontal and vertical scrolling reported in lines this update.
    pub fn scroll_lines(&self) -> Vec2 {
        self.scroll_lines
    }

    /// Total horizontal and vertical scrolling reported in physical pixels this update.
    pub fn scroll_pixels(&self) -> Vec2 {
        self.scroll_pixels
    }

    /// Printable characters received from key events and committed IME text this update.
    pub fn typed_text(&self) -> &str {
        &self.text
    }

    fn append_text(&mut self, text: &str) {
        self.text.extend(text.chars().filter(|c| !c.is_control()));
    }

    fn key_event(&mut self, key: PhysicalKey, state: ElementState, text: Option<&str>) {
        if let PhysicalKey::Code(code) = key {
            self.keys.transition(code, state);
        }
        if state.is_pressed()
            && let Some(text) = text
        {
            self.append_text(text);
        }
    }

    pub(crate) fn handle(&mut self, event: &WindowEvent) {
        match event {
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                let text = if *is_synthetic {
                    None
                } else {
                    event.text.as_deref()
                };
                self.key_event(event.physical_key, event.state, text);
            }
            WindowEvent::Ime(Ime::Commit(text)) => self.append_text(text),
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = Some(Vec2::new(position.x as f32, position.y as f32));
            }
            WindowEvent::CursorLeft { .. } => self.cursor = None,
            WindowEvent::MouseInput { state, button, .. } => {
                if self.mouse.transition(*button, *state) && state.is_pressed() {
                    self.clicks.push(Click {
                        button: *button,
                        position: self.cursor,
                    });
                }
            }
            WindowEvent::MouseWheel { delta, .. } => match delta {
                MouseScrollDelta::LineDelta(x, y) => self.scroll_lines += Vec2::new(*x, *y),
                MouseScrollDelta::PixelDelta(p) => {
                    self.scroll_pixels += Vec2::new(p.x as f32, p.y as f32)
                }
            },
            WindowEvent::Focused(false) => self.release_all(),
            _ => {}
        }
    }

    pub(crate) fn release_all(&mut self) {
        self.keys.release_all();
        self.mouse.release_all();
        self.cursor = None;
    }

    pub(crate) fn end_update(&mut self) {
        self.keys.end_update();
        self.mouse.end_update();
        self.clicks.clear();
        self.scroll_lines = Vec2::ZERO;
        self.scroll_pixels = Vec2::ZERO;
        self.text.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::event::{
        DeviceId,
        ElementState::{Pressed, Released},
        TouchPhase,
    };

    #[test]
    fn keys_track_edges_repeats_and_multiple_transitions_per_update() {
        let mut input = Input::default();
        let code = KeyCode::KeyA;
        let key = PhysicalKey::Code(code);
        input.key_event(key, Pressed, Some("a"));
        assert!(input.key_down(code) && input.key_pressed(code));
        input.end_update();
        input.key_event(key, Pressed, Some("a"));
        input.key_event(key, Pressed, Some("a"));
        assert!(!input.key_pressed(code));
        assert_eq!(input.typed_text(), "aa");
        input.key_event(key, Released, Some("a"));
        input.key_event(key, Pressed, None);
        assert!(input.key_pressed(code) && input.key_released(code) && input.key_down(code));
        input.end_update();
        assert!(!input.key_pressed(code) && !input.key_released(code));
        assert!(input.key_down(code));
        assert_eq!(input.typed_text(), "");
    }

    #[test]
    fn clicks_keep_event_positions_and_focus_loss_releases_held_input() {
        let mut input = Input::default();
        let id = DeviceId::dummy();
        let click = |state| WindowEvent::MouseInput {
            device_id: id,
            state,
            button: MouseButton::Left,
        };
        let cursor = |x, y| WindowEvent::CursorMoved {
            device_id: id,
            position: (x, y).into(),
        };
        input.handle(&cursor(6.0, 8.0));
        input.handle(&click(Pressed));
        input.handle(&click(Released));
        input.handle(&cursor(10.0, 12.0));
        input.handle(&click(Pressed));
        assert!(input.mouse_pressed(MouseButton::Left) && input.mouse_released(MouseButton::Left));
        assert_eq!(
            input
                .clicks()
                .iter()
                .map(|c| c.position.unwrap())
                .collect::<Vec<_>>(),
            [Vec2::new(6.0, 8.0), Vec2::new(10.0, 12.0)]
        );
        input.end_update();
        assert!(input.clicks().is_empty() && input.mouse_down(MouseButton::Left));
        let mut camera = Camera2d::default();
        camera.pan([1.0, 2.0]);
        camera.set_zoom(2.0);
        assert_eq!(input.mouse_world(&camera), Some(Vec2::new(6.0, 8.0)));
        input.key_event(PhysicalKey::Code(KeyCode::Space), Pressed, None);
        input.handle(&WindowEvent::Focused(false));
        assert!(input.key_released(KeyCode::Space) && !input.key_down(KeyCode::Space));
        assert!(input.mouse_released(MouseButton::Left) && !input.mouse_down(MouseButton::Left));
        assert_eq!(input.mouse_screen(), None);
    }

    #[test]
    fn scroll_units_and_committed_text_accumulate_for_one_update() {
        let mut input = Input::default();
        let wheel = |delta| WindowEvent::MouseWheel {
            device_id: DeviceId::dummy(),
            delta,
            phase: TouchPhase::Moved,
        };
        input.handle(&wheel(MouseScrollDelta::LineDelta(2.0, 1.0)));
        input.handle(&wheel(MouseScrollDelta::LineDelta(0.0, -3.0)));
        input.handle(&wheel(MouseScrollDelta::PixelDelta((1.5, 2.5).into())));
        input.handle(&WindowEvent::Ime(Ime::Preedit("x".into(), None)));
        input.handle(&WindowEvent::Ime(Ime::Commit("é\n猫".into())));
        assert_eq!(input.scroll_lines(), Vec2::new(2.0, -2.0));
        assert_eq!(input.scroll_pixels(), Vec2::new(1.5, 2.5));
        assert_eq!(input.typed_text(), "é猫");
        input.end_update();
        assert_eq!(input.scroll_lines(), Vec2::ZERO);
        assert_eq!(input.scroll_pixels(), Vec2::ZERO);
        assert_eq!(input.typed_text(), "");
    }
}
