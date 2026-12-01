use ratatui::layout::Rect;

pub const MIN_WIDTH: u16 = 32;
pub const MIN_HEIGHT: u16 = 20;
pub const STANDARD_WIDTH: u16 = 60;
pub const EXPANDED_WIDTH: u16 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutClass {
    TooSmall,
    Compact,
    Standard,
    Expanded,
}

impl LayoutClass {
    #[must_use]
    pub const fn classify(width: u16, height: u16) -> Self {
        if width < MIN_WIDTH || height < MIN_HEIGHT {
            Self::TooSmall
        } else if width < STANDARD_WIDTH {
            Self::Compact
        } else if width < EXPANDED_WIDTH {
            Self::Standard
        } else {
            Self::Expanded
        }
    }

    #[must_use]
    pub const fn for_area(area: Rect) -> Self {
        Self::classify(area.width, area.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_boundary() {
        for (width, height, expected) in [
            (1, 1, LayoutClass::TooSmall),
            (20, 10, LayoutClass::TooSmall),
            (31, 40, LayoutClass::TooSmall),
            (32, 19, LayoutClass::TooSmall),
            (32, 20, LayoutClass::Compact),
            (59, 80, LayoutClass::Compact),
            (60, 20, LayoutClass::Standard),
            (99, 60, LayoutClass::Standard),
            (100, 20, LayoutClass::Expanded),
            (160, 50, LayoutClass::Expanded),
        ] {
            assert_eq!(LayoutClass::classify(width, height), expected);
        }
    }
}
