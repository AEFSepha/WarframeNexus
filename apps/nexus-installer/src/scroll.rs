#[derive(Default, Clone, Copy, PartialEq)]
pub struct Scroll {
    pub first: i32,
    pub total: i32,
    pub visible: i32,
}
impl Scroll {
    pub fn maximum(self) -> i32 {
        (self.total - self.visible).max(0)
    }
    pub fn thumb(self, height: f32) -> (f32, f32) {
        if self.maximum() == 0 {
            return (0., height);
        }
        let length =
            (height * self.visible.max(1) as f32 / self.total.max(1) as f32).clamp(34., height);
        (
            (height - length) * self.first.clamp(0, self.maximum()) as f32 / self.maximum() as f32,
            length,
        )
    }
    pub fn target(self, offset: f32, height: f32) -> i32 {
        let (_, length) = self.thumb(height);
        if height <= length {
            0
        } else {
            (offset.clamp(0., height - length) / (height - length) * self.maximum() as f32).round()
                as i32
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thumb_maps_both_ends_and_clamps_drag() {
        let s = Scroll {
            first: 0,
            total: 100,
            visible: 20,
        };
        assert_eq!(s.thumb(270.), (0., 54.));
        assert_eq!(s.target(-50., 270.), 0);
        assert_eq!(s.target(1000., 270.), 80);
        assert_eq!(Scroll { first: 80, ..s }.thumb(270.), (216., 54.));
        assert_eq!(
            Scroll {
                first: 0,
                total: 1,
                visible: 20
            }
            .target(99., 270.),
            0
        );
    }
}
