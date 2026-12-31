use iced::Point;

use super::{Kind, VizData};
use crate::ui::theme::viz as v;

/// Rows of points, far to near (or, for the round ones, inner to outer), each row joined to the next.
pub struct Sheet {
    pub rows: Vec<Vec<Point>>,
    /// How strongly the whole sheet shows (1 in front).
    pub strength: f32,
}

/// The history's loudness at `age` columns ago (0 the newest) and band `band`, both between the cells around them.
fn sample(d: &VizData, age: f32, band: f32) -> f32 {
    let age = age.clamp(0.0, (v::COLS - 1) as f32);
    let band = band.clamp(0.0, (v::ROWS - 1) as f32);
    let (a0, b0) = (age.floor() as usize, band.floor() as usize);
    let (a1, b1) = ((a0 + 1).min(v::COLS - 1), (b0 + 1).min(v::ROWS - 1));
    let (ta, tb) = (age.fract(), band.fract());
    let at = |a: usize, b: usize| d.hist[((d.head + v::COLS - a) % v::COLS) * v::ROWS + b];
    let near = at(a0, b0) + (at(a0, b1) - at(a0, b0)) * tb;
    let far = at(a1, b0) + (at(a1, b1) - at(a1, b0)) * tb;
    near + (far - near) * ta
}

/// The age to read for a place `t` (0 to 1) along the direction the sound travels: it glides between two columns, so a new
/// column arriving moves nothing by a step.
fn age_at(d: &VizData, t: f32) -> f32 {
    t * (v::COLS - 1) as f32 - (d.since * v::COLS_PER_SEC).clamp(0.0, 1.0)
}

/// How many points across and rows deep a sheet `w` by `h` gets: fewer in a small widget.
pub fn mesh_size(w: f32, h: f32) -> (usize, usize) {
    (((w / v::MESH_SLOT) as usize).clamp(v::MESH_ACROSS.0, v::MESH_ACROSS.1), ((h / v::MESH_SLOT) as usize).clamp(v::MESH_DEEP.0, v::MESH_DEEP.1))
}

/// A landscape of the last seconds seen from a little above: the newest sound is born far away and comes nearer, the low
/// pitches run along the middle. `horizon` and `lift` are where the eye looks and how high it stands.
fn terrain(d: &VizData, w: f32, h: f32, horizon: f32, lift: f32) -> Sheet {
    let (across, deep) = mesh_size(w, h);
    let rows = (0..deep)
        .map(|i| {
            let near = i as f32 / (deep - 1) as f32;
            let z = v::Z_FAR + (v::Z_NEAR - v::Z_FAR) * near;
            (0..across)
                .map(|j| {
                    let u = j as f32 / (across - 1) as f32 * 2.0 - 1.0;
                    let height = sample(d, age_at(d, near), u.abs() * (v::ROWS - 1) as f32) * v::HILL;
                    Point::new(w / 2.0 + u * v::GROUND_HALF / z * w / 2.0, horizon + (lift - height) / z * h * v::FOCAL)
                })
                .collect()
        })
        .collect();
    Sheet { rows, strength: 1.0 }
}

/// A point of a disc seen at a slant: `r` from its middle (0 to 1) at `angle`, raised by `up`; the near side looks bigger.
fn slanted(w: f32, h: f32, r: f32, angle: f32, up: f32, tilt: f32) -> Point {
    let (sin, cos) = angle.sin_cos();
    let scale = (w * v::DISC_W).min(h * v::DISC_H);
    let near = 1.0 / (1.0 - sin * r * v::PERSPECTIVE);
    Point::new(w / 2.0 + cos * r * scale * near, h / 2.0 + (sin * r * tilt - up) * scale * near)
}

/// How many rings and how many points round each.
pub fn ring_size(w: f32, h: f32) -> (usize, usize) {
    let rings = ((w.min(h) / v::MESH_SLOT) as usize).clamp(v::RING_COUNT.0, v::RING_COUNT.1);
    (rings, v::ROUND)
}

/// Rings of the last seconds travelling out from the middle: a pool the beat drops into (`Vortex` winds the rings and lets
/// the middle sink).
fn round_sheet(d: &VizData, w: f32, h: f32, vortex: bool) -> Sheet {
    let (rings, round) = ring_size(w, h);
    let rows = (0..rings)
        .map(|i| {
            let r = (i + 1) as f32 / rings as f32;
            (0..=round)
                .map(|j| {
                    let turn = j as f32 / round as f32;
                    // Mirrored round the circle, so the ends meet.
                    let band = (turn * 2.0 - 1.0).abs() * (v::ROWS - 1) as f32;
                    let loud = sample(d, age_at(d, r), band);
                    let mut angle = turn * std::f32::consts::TAU;
                    let (up, tilt) = if vortex {
                        angle += (1.0 - r) * v::TWIST + d.time * v::VORTEX_SPIN;
                        (loud * v::WAVE_LIFT - (1.0 - r) * (1.0 - r) * v::FUNNEL, v::VORTEX_TILT)
                    } else {
                        (loud * v::WAVE_LIFT, v::POOL_TILT)
                    };
                    slanted(w, h, r, angle, up, tilt)
                })
                .collect()
        })
        .collect();
    Sheet { rows, strength: 1.0 }
}

/// Three thin discs of jagged lines seen almost edge-on, above each other; the middle one in front.
fn layers(d: &VizData, w: f32, h: f32) -> Vec<Sheet> {
    let (across, _) = mesh_size(w, h);
    let disc = |off: f32, strength: f32| {
        let rows = (0..v::LAYER_LINES)
            .map(|i| {
                let z = i as f32 / (v::LAYER_LINES - 1) as f32 * 2.0 - 1.0;
                let wide = (1.0 - z * z * v::LAYER_ROUND).sqrt();
                (0..across)
                    .map(|j| {
                        let x = j as f32 / (across - 1) as f32 * 2.0 - 1.0;
                        // Sharp where it is loud: neighbours stand at different heights.
                        let jag = v::JAG_FLOOR + (1.0 - v::JAG_FLOOR) * (j as f32 * v::JAG_STEPS.0 + i as f32 * v::JAG_STEPS.1).sin();
                        let loud = sample(d, age_at(d, (z + 1.0) * 0.25), x.abs() * (v::ROWS - 1) as f32);
                        Point::new(w / 2.0 + x * wide * w * v::LAYER_HALF, h / 2.0 + off * h + z * h * v::LAYER_THICK - loud * jag * wide * h * v::LAYER_LIFT)
                    })
                    .collect()
            })
            .collect();
        Sheet { rows, strength }
    };
    vec![disc(-v::LAYER_APART, v::LAYER_BEHIND), disc(v::LAYER_APART, v::LAYER_BEHIND), disc(0.0, 1.0)]
}

/// The sheets of a way that draws in space, in a picture `w` by `h`; none for the flat ways.
pub fn sheets(kind: Kind, d: &VizData, w: f32, h: f32) -> Vec<Sheet> {
    match kind {
        Kind::Terrain | Kind::Particles => vec![terrain(d, w, h, h * v::HORIZON, v::EYE)],
        Kind::Horizon => {
            // The same ground, and its image as a sky.
            let floor = terrain(d, w, h, h * v::HORIZON_MID, v::EYE_LOW);
            let sky = Sheet { rows: floor.rows.iter().map(|row| row.iter().map(|p| Point::new(p.x, h - p.y)).collect()).collect(), strength: floor.strength };
            vec![sky, floor]
        }
        Kind::Pool => vec![round_sheet(d, w, h, false)],
        Kind::Vortex => vec![round_sheet(d, w, h, true)],
        Kind::Layers => layers(d, w, h),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPACE: [Kind; 6] = [Kind::Terrain, Kind::Particles, Kind::Horizon, Kind::Pool, Kind::Layers, Kind::Vortex];

    fn playing(level: f32) -> VizData {
        let mut d = VizData::default();
        for _ in 0..200 {
            d.step(0.025, &[level; vizamba_audio::visualizer::BANDS], true);
        }
        d
    }

    #[test]
    fn every_way_in_space_has_finite_points_in_a_widget_and_full_screen() {
        for kind in SPACE {
            for (w, h) in [(96.0, 64.0), (328.0, 200.0), (1920.0, 900.0)] {
                let sheets = sheets(kind, &playing(0.9), w, h);
                assert!(!sheets.is_empty(), "{kind:?}");
                for p in sheets.iter().flat_map(|s| s.rows.iter().flatten()) {
                    assert!(p.x.is_finite() && p.y.is_finite(), "{kind:?} at {w} x {h}");
                }
            }
        }
        assert!(sheets(Kind::Bars, &playing(0.9), 300.0, 200.0).is_empty());
    }

    #[test]
    fn sound_raises_the_ground_and_silence_leaves_it_flat() {
        let (quiet, loud) = (VizData::default(), playing(0.9));
        let flat = sheets(Kind::Terrain, &quiet, 800.0, 400.0).remove(0);
        let hills = sheets(Kind::Terrain, &loud, 800.0, 400.0).remove(0);
        let row = flat.rows.len() - 1;
        assert!(flat.rows[row].iter().all(|p| (p.y - flat.rows[row][0].y).abs() < 0.01), "flat");
        assert!(hills.rows[row][hills.rows[row].len() / 2].y < flat.rows[row][0].y - 10.0, "raised");
    }

    #[test]
    fn a_new_column_of_history_moves_nothing_by_a_step() {
        let mut d = VizData::default();
        // Rising loudness, so every column differs from the next.
        for i in 0..80 {
            d.step(0.025, &[i as f32 / 100.0; vizamba_audio::visualizer::BANDS], true);
        }
        d.since = 1.0 / v::COLS_PER_SEC - 0.0001;
        let before = sample(&d, age_at(&d, 0.5), 3.0);
        // The next column: everything already heard is one column older.
        d.head = (d.head + 1) % v::COLS;
        d.since = 0.0;
        let after = sample(&d, age_at(&d, 0.5), 3.0);
        assert!((before - after).abs() < 0.02, "{before} then {after}");
    }

    #[test]
    fn a_small_picture_gets_fewer_points() {
        assert!(mesh_size(200.0, 120.0).0 < mesh_size(1600.0, 800.0).0);
        assert_eq!(mesh_size(10.0, 10.0), (v::MESH_ACROSS.0, v::MESH_DEEP.0));
        assert_eq!(mesh_size(9000.0, 9000.0), (v::MESH_ACROSS.1, v::MESH_DEEP.1));
    }
}
