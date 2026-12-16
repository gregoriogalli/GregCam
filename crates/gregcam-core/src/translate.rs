//! Traduzione dei valori da una camera all'altra, per allineare due webcam
//! diverse: stesso valore fisico dove c'e un'unita, stessa voce per le
//! scelte, e per il resto la stessa posizione rispetto al valore di fabbrica.

use crate::model::{ControlId, ControlInfo, ControlKind, Unit};
use std::collections::BTreeMap;

/// Voci considerate equivalenti se la camera di arrivo non ha quella esatta.
/// Molte webcam UVC non hanno "auto" ma "priorita diaframma", che per una
/// webcam a diaframma fisso e la stessa cosa.
fn fallback_keys(key: &str) -> &'static [&'static str] {
    match key {
        "auto" => &["aperture_priority", "shutter_priority"],
        "aperture_priority" => &["auto", "shutter_priority"],
        "shutter_priority" => &["auto", "aperture_priority"],
        _ => &[],
    }
}

fn to_physical(unit: Unit, v: i64) -> f64 {
    match unit {
        Unit::HundredMicroseconds => v as f64 / 10_000.0,
        Unit::Log2Seconds => 2f64.powf(v as f64),
        Unit::Kelvin => v as f64,
    }
}

fn from_physical(unit: Unit, x: f64) -> i64 {
    match unit {
        Unit::HundredMicroseconds => (x * 10_000.0).round() as i64,
        Unit::Log2Seconds => x.log2().round() as i64,
        Unit::Kelvin => x.round() as i64,
    }
}

fn same_dimension(a: Unit, b: Unit) -> bool {
    let time = |u| matches!(u, Unit::HundredMicroseconds | Unit::Log2Seconds);
    (time(a) && time(b)) || (a == Unit::Kelvin && b == Unit::Kelvin)
}

/// Mappa lineare a tratti: min->min, default->default, max->max.
fn relative(value: i64, (smin, sdef, smax): (i64, i64, i64), (dmin, ddef, dmax): (i64, i64, i64)) -> i64 {
    let v = value.clamp(smin, smax) as f64;
    let (smin, sdef, smax) = (smin as f64, sdef as f64, smax as f64);
    let (dmin, ddef, dmax) = (dmin as f64, ddef as f64, dmax as f64);
    let out = if v >= sdef {
        if smax > sdef { ddef + (v - sdef) / (smax - sdef) * (dmax - ddef) } else { ddef }
    } else if sdef > smin {
        ddef - (sdef - v) / (sdef - smin) * (ddef - dmin)
    } else {
        ddef
    };
    out.round() as i64
}

/// Traduce `value` del controllo `src` nel valore corrispondente di `dst`.
pub fn translate(src: &ControlInfo, value: i64, dst: &ControlInfo) -> Option<i64> {
    let out = match (&src.kind, &dst.kind) {
        (ControlKind::Menu { options: so, .. }, ControlKind::Menu { options: dop, .. }) => {
            let key = &so.iter().find(|o| o.value == value)?.key;
            let exact = dop.iter().find(|o| &o.key == key);
            let fallback = || {
                fallback_keys(key)
                    .iter()
                    .find_map(|k| dop.iter().find(|o| o.key == *k))
            };
            exact.or_else(fallback)?.value
        }
        (ControlKind::Bool { .. }, ControlKind::Bool { .. }) => (value != 0) as i64,
        // Su Windows l'auto esposizione e un menu manuale/auto, altrove puo
        // essere un menu diverso: i casi menu-menu sono coperti sopra.
        (
            ControlKind::Range { min: smin, max: smax, default: sdef, .. },
            ControlKind::Range { min: dmin, max: dmax, default: ddef, .. },
        ) => match (src.unit, dst.unit) {
            (Some(su), Some(du)) if same_dimension(su, du) => from_physical(du, to_physical(su, value)),
            _ => relative(value, (*smin, *sdef, *smax), (*dmin, *ddef, *dmax)),
        },
        _ => return None,
    };
    Some(dst.clamp(out))
}

/// Traduce tutti i valori di una camera nei valori di un'altra.
/// I controlli che la camera di arrivo non ha vengono saltati.
pub fn translate_all(src: &[ControlInfo], dst: &[ControlInfo]) -> BTreeMap<ControlId, i64> {
    src.iter()
        .filter_map(|s| {
            let d = dst.iter().find(|d| d.id == s.id && !d.read_only)?;
            Some((s.id, translate(s, s.value, d)?))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MenuOption;

    fn range(id: ControlId, min: i64, max: i64, default: i64, value: i64, unit: Option<Unit>) -> ControlInfo {
        ControlInfo { id, kind: ControlKind::Range { min, max, step: 1, default }, value, unit, read_only: false }
    }

    #[test]
    fn brightness_keeps_position_around_default() {
        // Linux 0..255 default 128 -> Windows -64..64 default 0
        let s = range(ControlId::Brightness, 0, 255, 128, 128, None);
        let d = range(ControlId::Brightness, -64, 64, 0, 0, None);
        assert_eq!(translate(&s, 128, &d), Some(0));
        assert_eq!(translate(&s, 255, &d), Some(64));
        assert_eq!(translate(&s, 0, &d), Some(-64));
        // a meta tra default e massimo
        assert_eq!(translate(&s, 128 + 127 / 2, &d), Some(32));
    }

    #[test]
    fn exposure_converts_units() {
        // 1/32 s: 312.5 x 100us su UVC, -5 su DirectShow
        let s = range(ControlId::ExposureTime, -13, -1, -4, -5, Some(Unit::Log2Seconds));
        let d = range(ControlId::ExposureTime, 3, 2047, 250, 250, Some(Unit::HundredMicroseconds));
        assert_eq!(translate(&s, -5, &d), Some(313));
        assert_eq!(translate(&d, 313, &s), Some(-5));
    }

    #[test]
    fn kelvin_is_kept_and_clamped() {
        let s = range(ControlId::WhiteBalanceTemperature, 2000, 7500, 4600, 7000, Some(Unit::Kelvin));
        let d = range(ControlId::WhiteBalanceTemperature, 2800, 6500, 4600, 4600, Some(Unit::Kelvin));
        assert_eq!(translate(&s, 4000, &d), Some(4000));
        assert_eq!(translate(&s, 7000, &d), Some(6500));
    }

    #[test]
    fn auto_exposure_falls_back_to_aperture_priority() {
        let menu = |opts: &[(i64, &str)]| ControlInfo {
            id: ControlId::AutoExposureMode,
            kind: ControlKind::Menu {
                options: opts.iter().map(|(v, k)| MenuOption { value: *v, key: (*k).into() }).collect(),
                default: opts[0].0,
            },
            value: opts[0].0,
            unit: None,
            read_only: false,
        };
        let windows = menu(&[(0, "manual"), (1, "auto")]);
        let uvc = menu(&[(1, "manual"), (8, "aperture_priority")]);
        assert_eq!(translate(&windows, 1, &uvc), Some(8));
        assert_eq!(translate(&uvc, 8, &windows), Some(1));
        assert_eq!(translate(&windows, 0, &uvc), Some(1));
    }
}
