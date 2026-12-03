use glam::Vec2;

/// An orthographic camera whose origin is the world point at the top-left pixel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera2d {
    origin: Vec2,
    zoom: f32,
}

impl Default for Camera2d {
    fn default() -> Self {
        Self {
            origin: Vec2::ZERO,
            zoom: 1.0,
        }
    }
}

impl Camera2d {
    /// Returns the world point at the top-left corner.
    pub fn origin(&self) -> Vec2 {
        self.origin
    }

    /// Moves the camera by a displacement in world units.
    pub fn pan(&mut self, delta: impl Into<Vec2>) {
        self.origin += delta.into();
    }

    /// Returns the number of physical pixels per world unit.
    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    /// Sets the number of physical pixels per world unit, keeping the origin fixed.
    ///
    /// # Panics
    ///
    /// Panics if `zoom` is non-finite or less than or equal to zero.
    pub fn set_zoom(&mut self, zoom: f32) {
        assert!(
            zoom.is_finite() && zoom > 0.0,
            "zoom must be finite and positive"
        );
        self.zoom = zoom;
    }

    /// Projects a world point into physical pixels.
    pub fn world_to_screen(&self, point: impl Into<Vec2>) -> Vec2 {
        (point.into() - self.origin) * self.zoom
    }

    /// Unprojects a physical pixel position into world coordinates.
    pub fn screen_to_world(&self, point: impl Into<Vec2>) -> Vec2 {
        point.into() / self.zoom + self.origin
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pan_and_zoom_round_trip() {
        let mut camera = Camera2d::default();
        let point = Vec2::new(-5.5, 16.25);
        assert_eq!(camera.world_to_screen(point), point);
        camera.pan([-10.0, 8.0]);
        camera.set_zoom(2.0);
        assert_eq!(camera.world_to_screen(point), Vec2::new(9.0, 16.5));
        assert_eq!(camera.screen_to_world([9.0, 16.5]), point);
        assert_eq!(camera.screen_to_world(Vec2::ZERO), camera.origin());
    }

    #[test]
    #[should_panic(expected = "zoom must be finite and positive")]
    fn rejects_zero_zoom() {
        Camera2d::default().set_zoom(0.0);
    }
}
