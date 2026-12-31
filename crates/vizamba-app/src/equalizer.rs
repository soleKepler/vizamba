use serde::{Deserialize, Serialize};
use vizamba_audio::eq::BANDS;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub gains: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileName(pub String);

impl std::fmt::Display for ProfileName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Only the words shown: the built-in names are saved and compared in English, a user's own name is never changed.
        match PRESETS.iter().map(|(n, _)| *n).chain([CUSTOM]).find(|n| *n == self.0) {
            Some(built_in) => f.write_str(crate::i18n::tr(built_in)),
            None => f.write_str(&self.0),
        }
    }
}

pub const CUSTOM: &str = "Custom";

use vizamba_audio::eq::PRESETS;

pub fn presets() -> Vec<Profile> {
    PRESETS.iter().map(|(n, g)| Profile { name: n.to_string(), gains: g.to_vec() }).collect()
}

pub fn is_preset(name: &str) -> bool {
    PRESETS.iter().any(|(n, _)| n.eq_ignore_ascii_case(name.trim()))
}

pub fn gains_array(v: &[f32]) -> [f32; BANDS] {
    let mut out = [0.0; BANDS];
    for (o, g) in out.iter_mut().zip(v) {
        *o = g.clamp(-vizamba_audio::eq::MAX_DB, vizamba_audio::eq::MAX_DB);
    }
    out
}

pub fn all(user: &[Profile]) -> Vec<Profile> {
    let mut v = presets();
    v.extend(user.iter().cloned());
    v
}

pub fn name_for(gains: &[f32; BANDS], user: &[Profile], chosen: Option<&str>) -> String {
    let same = |p: &Profile| gains_array(&p.gains).iter().zip(gains).all(|(a, b)| (a - b).abs() < 0.01);
    let list = all(user);
    if let Some(p) = chosen.and_then(|c| list.iter().find(|p| p.name == c)).filter(|p| same(p)) {
        return p.name.clone();
    }
    user.iter().find(|p| same(p)).or_else(|| list.iter().find(|p| same(p))).map_or_else(|| CUSTOM.to_string(), |p| p.name.clone())
}

pub fn save(user: &mut Vec<Profile>, name: &str, gains: &[f32; BANDS]) -> Result<(), &'static str> {
    let name = name.trim();
    if name.is_empty() {
        return Err(crate::i18n::tr("Give the profile a name."));
    }
    if is_preset(name) || name.eq_ignore_ascii_case(CUSTOM) {
        return Err(crate::i18n::tr("That name belongs to a built-in profile. Choose another name."));
    }
    match user.iter_mut().find(|p| p.name.eq_ignore_ascii_case(name)) {
        Some(p) => p.gains = gains.to_vec(),
        None => user.push(Profile { name: name.to_string(), gains: gains.to_vec() }),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_is_found_by_its_gains_and_anything_else_is_custom() {
        assert_eq!(name_for(&[0.0; BANDS], &[], None), vizamba_audio::eq::FLAT);
        assert_eq!(name_for(&gains_array(&presets()[1].gains), &[], None), "Bass boost");
        let mut odd = [0.0; BANDS];
        odd[2] = 1.0;
        assert_eq!(name_for(&odd, &[], None), CUSTOM);
        let mine = vec![Profile { name: "Mine".into(), gains: odd.to_vec() }];
        assert_eq!(name_for(&odd, &mine, None), "Mine");
    }

    #[test]
    fn saving_needs_a_free_name_and_overwrites_your_own() {
        let mut user = Vec::new();
        let g = [1.0; BANDS];
        assert!(save(&mut user, "  ", &g).is_err());
        assert!(save(&mut user, "rock", &g).is_err(), "a built-in name, whatever its case");
        assert!(save(&mut user, "Custom", &g).is_err());
        assert!(save(&mut user, "Night", &g).is_ok());
        assert!(save(&mut user, "night", &[2.0; BANDS]).is_ok());
        assert_eq!(user.len(), 1);
        assert_eq!(user[0].gains[0], 2.0);
    }

    #[test]
    fn gains_are_limited_to_the_range_and_short_lists_are_padded() {
        let g = gains_array(&[50.0, -50.0, 3.0]);
        assert_eq!(g[0], vizamba_audio::eq::MAX_DB);
        assert_eq!(g[1], -vizamba_audio::eq::MAX_DB);
        assert_eq!(g[2], 3.0);
        assert_eq!(g[9], 0.0);
    }

    #[test]
    fn a_profile_saved_with_a_built_in_profiles_gains_stays_selectable() {
        let bass = gains_array(&presets()[1].gains);
        let mut mine = Vec::new();
        save(&mut mine, "Mine", &bass).unwrap();
        assert_eq!(name_for(&bass, &mine, None), "Mine");
        assert_eq!(name_for(&bass, &mine, Some("Bass boost")), "Bass boost");
        assert_eq!(name_for(&bass, &mine, Some("Mine")), "Mine");
    }
}
