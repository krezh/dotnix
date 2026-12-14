//! Where things go on a screen. The lock is laid out for one 1600 by 900 and grows with the screen,
//! what is in a corner staying by that corner.

const WIDTH: f32 = 1600.0;
const HEIGHT: f32 = 900.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// Logical pixels.
    pub size: (f32, f32),
    /// How many times the size it was laid out for.
    pub k: f32,
}

impl Ground {
    pub fn new(size: (f32, f32)) -> Self {
        Self {
            size,
            k: (size.0 / WIDTH).min(size.1 / HEIGHT).max(0.1),
        }
    }

    pub fn middle(&self, x: f32, y: f32) -> (f32, f32) {
        (
            self.size.0 / 2.0 + (x - WIDTH / 2.0) * self.k,
            self.size.1 / 2.0 + (y - HEIGHT / 2.0) * self.k,
        )
    }

    pub fn top_right(&self, x: f32, y: f32) -> (f32, f32) {
        (self.size.0 - (WIDTH - x) * self.k, y * self.k)
    }

    pub fn bottom_left(&self, x: f32, y: f32) -> (f32, f32) {
        (x * self.k, self.size.1 - (HEIGHT - y) * self.k)
    }

    pub fn bottom_right(&self, x: f32, y: f32) -> (f32, f32) {
        (
            self.size.0 - (WIDTH - x) * self.k,
            self.size.1 - (HEIGHT - y) * self.k,
        )
    }
}

#[cfg(test)]
#[path = "ground_test.rs"]
mod tests;
