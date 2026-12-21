//! Modello comune dei controlli, uguale su tutte le piattaforme.

use serde::{Deserialize, Serialize};

/// I controlli che GregCamSettings conosce. Ogni backend traduce questi id nei
/// controlli nativi (selettori UVC, proprieta DirectShow, CID V4L2).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum ControlId {
    AutoExposureMode,
    ExposureTime,
    Gain,
    Iris,
    Brightness,
    Contrast,
    Hue,
    Saturation,
    Sharpness,
    Gamma,
    WhiteBalanceAuto,
    WhiteBalanceTemperature,
    PowerLineFrequency,
    BacklightCompensation,
    FocusAuto,
    Focus,
    Zoom,
    Pan,
    Tilt,
}

impl ControlId {
    pub const ALL: [ControlId; 19] = [
        ControlId::AutoExposureMode,
        ControlId::ExposureTime,
        ControlId::Gain,
        ControlId::Iris,
        ControlId::Brightness,
        ControlId::Contrast,
        ControlId::Hue,
        ControlId::Saturation,
        ControlId::Sharpness,
        ControlId::Gamma,
        ControlId::WhiteBalanceAuto,
        ControlId::WhiteBalanceTemperature,
        ControlId::PowerLineFrequency,
        ControlId::BacklightCompensation,
        ControlId::FocusAuto,
        ControlId::Focus,
        ControlId::Zoom,
        ControlId::Pan,
        ControlId::Tilt,
    ];

    /// I controlli "automatici" vanno scritti prima di quelli manuali:
    /// molte camere ignorano un valore manuale finche l'automatico e attivo.
    pub fn is_auto_switch(self) -> bool {
        matches!(
            self,
            ControlId::AutoExposureMode | ControlId::WhiteBalanceAuto | ControlId::FocusAuto
        )
    }

    /// Il controllo automatico da cui dipende questo controllo manuale, se c'e.
    pub fn governed_by(self) -> Option<ControlId> {
        match self {
            ControlId::ExposureTime | ControlId::Iris => Some(ControlId::AutoExposureMode),
            ControlId::WhiteBalanceTemperature => Some(ControlId::WhiteBalanceAuto),
            ControlId::Focus => Some(ControlId::FocusAuto),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ControlId::AutoExposureMode => "auto_exposure_mode",
            ControlId::ExposureTime => "exposure_time",
            ControlId::Gain => "gain",
            ControlId::Iris => "iris",
            ControlId::Brightness => "brightness",
            ControlId::Contrast => "contrast",
            ControlId::Hue => "hue",
            ControlId::Saturation => "saturation",
            ControlId::Sharpness => "sharpness",
            ControlId::Gamma => "gamma",
            ControlId::WhiteBalanceAuto => "white_balance_auto",
            ControlId::WhiteBalanceTemperature => "white_balance_temperature",
            ControlId::PowerLineFrequency => "power_line_frequency",
            ControlId::BacklightCompensation => "backlight_compensation",
            ControlId::FocusAuto => "focus_auto",
            ControlId::Focus => "focus",
            ControlId::Zoom => "zoom",
            ControlId::Pan => "pan",
            ControlId::Tilt => "tilt",
        }
    }

    pub fn parse(s: &str) -> Option<ControlId> {
        ControlId::ALL.into_iter().find(|c| c.as_str() == s)
    }
}

/// Unita di misura del valore grezzo, cosi l'interfaccia puo mostrare
/// secondi o kelvin invece di numeri senza senso.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    /// Multipli di 100 microsecondi (UVC e V4L2).
    HundredMicroseconds,
    /// Esponente in base 2 dei secondi (DirectShow: -5 = 1/32 s).
    Log2Seconds,
    Kelvin,
}

/// Una voce di un controllo a scelta. `key` e normalizzata e uguale su tutte
/// le piattaforme ("manual", "auto", "50hz"...), `value` e il valore nativo.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct MenuOption {
    pub value: i64,
    pub key: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ControlKind {
    Range { min: i64, max: i64, step: i64, default: i64 },
    Bool { default: bool },
    Menu { options: Vec<MenuOption>, default: i64 },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ControlInfo {
    pub id: ControlId,
    pub kind: ControlKind,
    pub value: i64,
    pub unit: Option<Unit>,
    pub read_only: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct CameraInfo {
    /// Identificativo stabile tra un avvio e l'altro, usato per i profili.
    pub id: String,
    pub name: String,
    pub vendor_id: Option<u16>,
    pub product_id: Option<u16>,
}

impl ControlInfo {
    pub fn default_value(&self) -> i64 {
        match &self.kind {
            ControlKind::Range { default, .. } => *default,
            ControlKind::Bool { default } => *default as i64,
            ControlKind::Menu { default, .. } => *default,
        }
    }

    /// Riporta un valore dentro i limiti del controllo, allineato al passo.
    pub fn clamp(&self, value: i64) -> i64 {
        match &self.kind {
            ControlKind::Range { min, max, step, .. } => {
                let v = value.clamp(*min, *max);
                if *step > 1 {
                    min + ((v - min) / step) * step
                } else {
                    v
                }
            }
            ControlKind::Bool { .. } => (value != 0) as i64,
            ControlKind::Menu { options, .. } => {
                if options.iter().any(|o| o.value == value) {
                    value
                } else {
                    self.value
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_respects_step() {
        let c = ControlInfo {
            id: ControlId::Focus,
            kind: ControlKind::Range { min: 0, max: 255, step: 5, default: 0 },
            value: 0,
            unit: None,
            read_only: false,
        };
        assert_eq!(c.clamp(300), 255);
        assert_eq!(c.clamp(12), 10);
        assert_eq!(c.clamp(-4), 0);
    }

    #[test]
    fn ids_round_trip() {
        for id in ControlId::ALL {
            assert_eq!(ControlId::parse(id.as_str()), Some(id));
        }
    }
}

/// Un modo video dichiarato dalla camera.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct VideoMode {
    pub width: u32,
    pub height: u32,
    /// Fotogrammi al secondo massimi per questa risoluzione, se noti.
    pub fps: Option<f32>,
    /// Formato dei pixel: "MJPEG", "YUYV", "H264"...
    pub format: String,
}

/// Il modo con piu pixel; a parita, quello con piu fotogrammi al secondo.
pub fn best_mode(modes: &[VideoMode]) -> Option<VideoMode> {
    modes
        .iter()
        .max_by(|a, b| {
            let pa = a.width as u64 * a.height as u64;
            let pb = b.width as u64 * b.height as u64;
            pa.cmp(&pb).then(
                a.fps
                    .unwrap_or(0.0)
                    .partial_cmp(&b.fps.unwrap_or(0.0))
                    .unwrap_or(std::cmp::Ordering::Equal),
            )
        })
        .cloned()
}
