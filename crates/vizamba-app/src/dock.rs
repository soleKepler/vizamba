use iced::{Point, Rectangle, Size, Vector};

use crate::ui::theme::{size, space};

/// The shortcut's box (the button, plus the options button that slides in at its left: `expand` 0 to 1) and the popup above it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Geometry {
    /// The whole box, as wide as it is now.
    pub bar: Rectangle,
    /// The main button, always at the bottom right.
    pub button: Rectangle,
    /// The widget's popup (the card, including its strip at the top).
    pub pop: Rectangle,
}

/// Place the shortcut inside `page`. `fx` and `fy` (0 to 1) say where it is between the corners: `fx` 0 is at the right,
/// 1 at the left; `fy` 0 is at the bottom, 1 at the top (`space.l` from the edges in the corners). The popup is as big as
/// `step` (0 to 2) says but never bigger than the room, aligned with the button's outer edge (right-aligned in a right corner,
/// left-aligned in a left one) and kept inside the page; it opens above a button in the lower half and below one in the upper
/// half. `hide` (0 to 1) slides the button out of the page (down or up, towards the nearer edge: the auto-hide option); the
/// popup then takes the room the button had. `shift` slides the button off something clickable under it (never past the
/// page's margins); the options button grows from the button towards the page's middle.
pub fn geometry(page: Rectangle, step: usize, expand: f32, hide: f32, fx: f32, fy: f32, shift: Vector) -> Geometry {
    let step = step.min(size::DOCK_SIZES.len() - 1);
    let (right, bottom) = (page.x + page.width - space::L, page.y + page.height - space::L);
    let btn = size::DOCK_BTN;
    let (fx, fy) = (fx.clamp(0.0, 1.0), fy.clamp(0.0, 1.0));
    let bar_w = btn + btn * expand.clamp(0.0, 1.0);
    let travel_x = (page.width - 2.0 * space::L - btn).max(0.0);
    let travel_y = (page.height - 2.0 * space::L - btn).max(0.0);
    let bx = (right - btn - fx * travel_x + shift.x).clamp(page.x + space::L, (right - btn).max(page.x + space::L));
    let by = (bottom - btn - fy * travel_y + shift.y).clamp(page.y + space::L, (bottom - btn).max(page.y + space::L));
    let (left_side, top_half) = (fx > 0.5, fy > 0.5);
    let hide = hide.clamp(0.0, 1.0);
    // Sliding out puts it fully beyond the nearer edge of the page.
    let drop = if top_half { -hide * (by + btn - page.y) } else { hide * (page.y + page.height - by) };
    let button = Rectangle::new(Point::new(bx, by + drop), Size::new(btn, btn));
    let bar = Rectangle::new(Point::new(if left_side { bx } else { bx + btn - bar_w }, by + drop), Size::new(bar_w, btn));
    let (w, h) = size::DOCK_SIZES[step];
    let w = w.min((page.width - 2.0 * space::L).max(0.0));
    let x = if left_side { bx } else { bx + btn - w }.clamp(page.x + space::L, (right - w).max(page.x + space::L));
    let pop = if top_half {
        let top = (by + btn + space::XS) + hide * (page.y + space::L - (by + btn + space::XS));
        let h = h.min((bottom - top).max(0.0));
        Rectangle::new(Point::new(x, top), Size::new(w, h))
    } else {
        let low = (by - space::XS) + hide * ((page.y + page.height - space::L) - (by - space::XS));
        let h = h.min((low - page.y - space::L).max(0.0));
        Rectangle::new(Point::new(x, low - h), Size::new(w, h))
    };
    Geometry { bar, button, pop }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_button_keeps_its_distance_from_the_right_and_bottom() {
        let page = Rectangle::new(Point::new(208.0, 41.0), Size::new(900.0, 700.0));
        let g = geometry(page, 1, 0.0, 0.0, 0.0, 0.0, Vector::ZERO);
        assert_eq!(page.x + page.width - (g.button.x + g.button.width), space::L);
        assert_eq!(page.y + page.height - (g.button.y + g.button.height), space::L);
        assert_eq!(g.bar, g.button, "closed and not hovered, the box is the button");
    }

    #[test]
    fn the_box_grows_to_the_left_when_the_options_button_slides_in() {
        let page = Rectangle::new(Point::new(0.0, 0.0), Size::new(900.0, 700.0));
        let (a, b) = (geometry(page, 1, 0.0, 0.0, 0.0, 0.0, Vector::ZERO), geometry(page, 1, 1.0, 0.0, 0.0, 0.0, Vector::ZERO));
        assert_eq!(a.bar.x + a.bar.width, b.bar.x + b.bar.width, "the right edge stays");
        assert_eq!(b.bar.width, 2.0 * size::DOCK_BTN);
    }

    #[test]
    fn the_popup_sits_right_above_the_button_and_stays_inside_the_page() {
        for (w, h) in [(900.0, 700.0), (500.0, 400.0), (360.0, 300.0), (240.0, 200.0)] {
            let page = Rectangle::new(Point::new(100.0, 40.0), Size::new(w, h));
            for step in 0..3 {
                let g = geometry(page, step, 0.0, 0.0, 0.0, 0.0, Vector::ZERO);
                assert!(g.pop.x >= page.x && g.pop.x + g.pop.width <= page.x + page.width + 0.01, "{w}x{h} step {step}: inside sideways");
                assert!(g.pop.y >= page.y - 0.01 && g.pop.y + g.pop.height <= g.button.y + 0.01, "{w}x{h} step {step}: above the button");
                assert!(g.pop.width >= 0.0 && g.pop.height >= 0.0);
            }
        }
    }

    #[test]
    fn auto_hide_slides_the_button_out_of_the_page_and_gives_its_room_to_the_popup() {
        let page = Rectangle::new(Point::new(100.0, 40.0), Size::new(900.0, 700.0));
        let (shown, hidden) = (geometry(page, 2, 0.0, 0.0, 0.0, 0.0, Vector::ZERO), geometry(page, 2, 0.0, 1.0, 0.0, 0.0, Vector::ZERO));
        assert!(hidden.button.y >= page.y + page.height, "fully below the page's bottom edge");
        assert!(hidden.pop.y + hidden.pop.height > shown.pop.y + shown.pop.height, "the popup sits lower");
        assert_eq!(page.y + page.height - (hidden.pop.y + hidden.pop.height), space::L, "with the same margin as the button had");
        let small = Rectangle::new(Point::new(0.0, 0.0), Size::new(500.0, 400.0));
        assert!(geometry(small, 2, 0.0, 1.0, 0.0, 0.0, Vector::ZERO).pop.height > geometry(small, 2, 0.0, 0.0, 0.0, 0.0, Vector::ZERO).pop.height);
    }

    #[test]
    fn a_bigger_step_is_a_bigger_popup_when_there_is_room() {
        let page = Rectangle::new(Point::new(0.0, 0.0), Size::new(1400.0, 1000.0));
        let (s, m, l) = (geometry(page, 0, 0.0, 0.0, 0.0, 0.0, Vector::ZERO).pop, geometry(page, 1, 0.0, 0.0, 0.0, 0.0, Vector::ZERO).pop, geometry(page, 2, 0.0, 0.0, 0.0, 0.0, Vector::ZERO).pop);
        assert!(s.width < m.width && m.width < l.width && s.height < m.height && m.height < l.height);
    }

    #[test]
    fn at_the_top_corner_the_popup_opens_below_and_a_free_button_stays_inside_the_page() {
        let page = Rectangle::new(Point::new(100.0, 40.0), Size::new(900.0, 700.0));
        let top = geometry(page, 1, 0.0, 0.0, 0.0, 1.0, Vector::ZERO);
        assert_eq!(top.button.y, page.y + space::L, "in the top right corner");
        assert!(top.pop.y >= top.button.y + top.button.height, "the popup is below the button");
        assert!(top.pop.y + top.pop.height <= page.y + page.height);
        for (fx, fy) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.5, 0.5), (0.3, 0.9), (0.0, 0.5)] {
            for hide in [0.0, 0.5, 1.0] {
                let g = geometry(page, 2, 1.0, hide, fx, fy, Vector::ZERO);
                assert!(g.pop.x >= page.x && g.pop.x + g.pop.width <= page.x + page.width + 0.01, "({fx},{fy},{hide}) popup inside sideways");
                assert!(g.pop.y >= page.y - 0.01 && g.pop.y + g.pop.height <= page.y + page.height + 0.01, "({fx},{fy},{hide}) popup inside");
            }
        }
        let hidden_top = geometry(page, 1, 0.0, 1.0, 0.0, 1.0, Vector::ZERO);
        assert!(hidden_top.button.y + hidden_top.button.height <= page.y, "slides out above the page");
    }

    #[test]
    fn the_left_corners_mirror_the_right_ones() {
        let page = Rectangle::new(Point::new(100.0, 40.0), Size::new(900.0, 700.0));
        for fy in [0.0, 1.0] {
            let g = geometry(page, 1, 1.0, 0.0, 1.0, fy, Vector::ZERO);
            assert_eq!(g.button.x - page.x, space::L, "{fy}: space.l from the left edge");
            assert_eq!(g.bar.x, g.button.x, "the options button grows towards the middle");
            assert_eq!(g.pop.x, g.button.x, "the popup is left-aligned with the button");
            assert!(g.pop.x + g.pop.width <= page.x + page.width);
        }
    }

    #[test]
    fn a_shift_slides_the_button_but_never_out_of_the_page() {
        let page = Rectangle::new(Point::new(100.0, 40.0), Size::new(900.0, 700.0));
        let moved = geometry(page, 1, 0.0, 0.0, 0.0, 1.0, Vector::new(-100.0, 60.0));
        let rest = geometry(page, 1, 0.0, 0.0, 0.0, 1.0, Vector::ZERO);
        assert_eq!(moved.button.x, rest.button.x - 100.0);
        assert_eq!(moved.button.y, rest.button.y + 60.0);
        let far = geometry(page, 1, 0.0, 0.0, 0.0, 1.0, Vector::new(-5000.0, 5000.0));
        assert!(far.button.x >= page.x + space::L && far.button.y + far.button.height <= page.y + page.height - space::L);
        let left = geometry(page, 1, 0.0, 0.0, 1.0, 0.0, Vector::new(5000.0, -5000.0));
        assert!(left.button.x + left.button.width <= page.x + page.width - space::L && left.button.y >= page.y + space::L);
    }
}
