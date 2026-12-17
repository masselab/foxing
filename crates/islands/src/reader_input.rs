const TAP_EDGE_SHARE: f64 = 0.3;
const SWIPE_MIN_DISTANCE: f64 = 50.0;
const SWIPE_HORIZONTAL_BIAS: f64 = 1.5;
const SWIPE_MAX_MILLIS: f64 = 800.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageTurn {
    Previous,
    Next,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Swipe {
    TowardLeft,
    TowardRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TapZone {
    LeftEdge,
    RightEdge,
}

struct Binding {
    turn: PageTurn,
    key: Option<&'static str>,
    swipe: Option<Swipe>,
    tap: Option<TapZone>,
}

const BINDINGS: [Binding; 2] = [
    Binding {
        turn: PageTurn::Previous,
        key: Some("ArrowLeft"),
        swipe: Some(Swipe::TowardRight),
        tap: Some(TapZone::LeftEdge),
    },
    Binding {
        turn: PageTurn::Next,
        key: Some("ArrowRight"),
        swipe: Some(Swipe::TowardLeft),
        tap: Some(TapZone::RightEdge),
    },
];

impl PageTurn {
    pub fn offset(self) -> isize {
        match self {
            Self::Previous => -1,
            Self::Next => 1,
        }
    }

    fn bound(matches: impl Fn(&Binding) -> bool) -> Option<Self> {
        BINDINGS
            .iter()
            .find(|binding| matches(binding))
            .map(|binding| binding.turn)
    }
}

#[derive(Clone, Copy)]
pub struct SwipeStart {
    pub x: f64,
    pub y: f64,
    pub at: f64,
}

pub struct KeyPress<'a> {
    pub key: &'a str,
    pub modified: bool,
}

pub fn turn_for_key(press: &KeyPress<'_>) -> Option<PageTurn> {
    if press.modified {
        return None;
    }
    PageTurn::bound(|binding| binding.key == Some(press.key))
}

pub fn turn_for_swipe(start: SwipeStart, end_x: f64, end_y: f64, now: f64) -> Option<PageTurn> {
    let delta_x = end_x - start.x;
    let delta_y = end_y - start.y;
    let quick = now - start.at <= SWIPE_MAX_MILLIS;
    let horizontal =
        delta_x.abs() > SWIPE_MIN_DISTANCE && delta_x.abs() > delta_y.abs() * SWIPE_HORIZONTAL_BIAS;
    if !(quick && horizontal) {
        return None;
    }
    let swipe = if delta_x < 0.0 {
        Swipe::TowardLeft
    } else {
        Swipe::TowardRight
    };
    PageTurn::bound(|binding| binding.swipe == Some(swipe))
}

pub fn turn_for_tap(x: f64, width: f64) -> Option<PageTurn> {
    if width <= 0.0 {
        return None;
    }
    let share = x / width;
    let zone = if share < TAP_EDGE_SHARE {
        TapZone::LeftEdge
    } else if share > 1.0 - TAP_EDGE_SHARE {
        TapZone::RightEdge
    } else {
        return None;
    };
    PageTurn::bound(|binding| binding.tap == Some(zone))
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: SwipeStart = SwipeStart {
        x: 500.0,
        y: 300.0,
        at: 0.0,
    };

    fn key(key: &str) -> Option<PageTurn> {
        turn_for_key(&KeyPress {
            key,
            modified: false,
        })
    }

    fn sample_swipe(swipe: Swipe) -> Option<PageTurn> {
        let end_x = match swipe {
            Swipe::TowardLeft => START.x - 100.0,
            Swipe::TowardRight => START.x + 100.0,
        };
        turn_for_swipe(START, end_x, START.y, START.at + 100.0)
    }

    fn sample_tap(zone: TapZone) -> Option<PageTurn> {
        match zone {
            TapZone::LeftEdge => turn_for_tap(50.0, 1000.0),
            TapZone::RightEdge => turn_for_tap(950.0, 1000.0),
        }
    }

    #[test]
    fn every_declared_input_of_a_binding_triggers_that_binding() {
        for binding in &BINDINGS {
            let triggered = [
                binding.key.map(key),
                binding.swipe.map(sample_swipe),
                binding.tap.map(sample_tap),
            ];
            for turn in triggered.into_iter().flatten() {
                assert_eq!(turn, Some(binding.turn));
            }
        }
    }

    #[test]
    fn page_turns_follow_reading_direction_conventions() {
        assert_eq!(key("ArrowRight"), Some(PageTurn::Next));
        assert_eq!(sample_swipe(Swipe::TowardLeft), Some(PageTurn::Next));
        assert_eq!(sample_tap(TapZone::RightEdge), Some(PageTurn::Next));
        assert_eq!(key("ArrowLeft"), Some(PageTurn::Previous));
    }

    #[test]
    fn arrows_with_a_modifier_are_left_to_the_browser() {
        let back = KeyPress {
            key: "ArrowLeft",
            modified: true,
        };
        assert_eq!(turn_for_key(&back), None);
        assert_eq!(key("ArrowUp"), None);
    }

    #[test]
    fn slow_short_or_vertical_swipes_turn_nothing() {
        assert_eq!(turn_for_swipe(START, 400.0, 300.0, 2000.0), None);
        assert_eq!(turn_for_swipe(START, 480.0, 300.0, 100.0), None);
        assert_eq!(turn_for_swipe(START, 400.0, 500.0, 100.0), None);
    }

    #[test]
    fn taps_near_the_edges_turn_pages_and_the_middle_does_not() {
        assert_eq!(turn_for_tap(50.0, 1000.0), Some(PageTurn::Previous));
        assert_eq!(turn_for_tap(950.0, 1000.0), Some(PageTurn::Next));
        assert_eq!(turn_for_tap(500.0, 1000.0), None);
        assert_eq!(turn_for_tap(10.0, 0.0), None);
    }
}
