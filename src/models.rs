//! Known Nothing / CMF audio models and the controls each one has.
//! Hand-written facts only; decoding notes and confidence tags live in docs/PROTOCOL.md.

use crate::protocol::{Anc, Codec, Control, Eq as EqPreset, Slot};

/// Whether a control is offered for a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    /// Not offered and never requested.
    Never,
    /// Offered and requested.
    Always,
    /// Requested, shown only once the device has answered.
    IfAnswered,
}

impl Show {
    pub fn asks(self) -> bool {
        self != Show::Never
    }
    pub fn visible(self, answered: bool) -> bool {
        match self {
            Show::Never => false,
            Show::Always => true,
            Show::IfAnswered => answered,
        }
    }
}

/// Noise control a model offers.
#[derive(Debug)]
pub struct AncCaps {
    /// Selectable noise-cancelling levels, low to adaptive. One entry means no level picker.
    pub levels: &'static [Anc],
    pub transparency: bool,
    pub off: bool,
}

/// Settings-page features of a model. Only Ear (2) and Headphone (1) have any.
pub struct Settings {
    pub dual: bool,
    /// Codecs offered, AAC first; empty hides the picker.
    pub codecs: &'static [Codec],
    pub find: bool,
    /// Writable button slots, in the order the settings page shows them.
    pub slots: &'static [Slot],
}

const NO_SETTINGS: Settings = Settings {
    dual: false,
    codecs: &[],
    find: false,
    slots: &[],
};

const fn slot(
    group: &'static str,
    name: &'static str,
    device: u8,
    button: u8,
    gesture: u8,
    allowed: &'static [u8],
    default: u8,
) -> Slot {
    Slot {
        group,
        name,
        device,
        button,
        gesture,
        allowed,
        default,
    }
}

const BTN: &[u8] = &[11, 10, 27, 29, 34, 1];
const HEADPHONE1: Settings = Settings {
    dual: true,
    codecs: &[Codec::Aac, Codec::Ldac],
    find: true,
    slots: &[
        slot("Button", "Press", 6, 10, 1, BTN, 11),
        slot("Button", "Press and hold", 6, 10, 7, BTN, 1),
        slot(
            "Roller",
            "Press and hold",
            6,
            1,
            7,
            &[10, 20, 21, 22, 1],
            22,
        ),
    ],
};

const TRACK: &[u8] = &[8, 9, 11];
const HOLD: &[u8] = &[10, 20, 21, 22, 18, 19, 11];
const HOLD2: &[u8] = &[10, 20, 21, 22, 18, 19, 11, 1];
const EAR2: Settings = Settings {
    dual: true,
    codecs: &[Codec::Aac, Codec::Lhdc],
    find: false,
    slots: &[
        slot("Left bud", "Double press", 2, 1, 2, TRACK, 9),
        slot("Right bud", "Double press", 3, 1, 2, TRACK, 9),
        slot("Left bud", "Triple press", 2, 1, 3, TRACK, 8),
        slot("Right bud", "Triple press", 3, 1, 3, TRACK, 8),
        slot("Left bud", "Press and hold", 2, 1, 7, HOLD, 22),
        slot("Right bud", "Press and hold", 3, 1, 7, HOLD, 22),
        slot("Left bud", "Double press and hold", 2, 1, 9, HOLD2, 1),
        slot("Right bud", "Double press and hold", 3, 1, 9, HOLD2, 1),
    ],
};

pub struct ModelInfo {
    /// Model id as the device reports it, e.g. "B155". Empty for an unknown model.
    pub id: &'static str,
    /// Bluetooth names the model advertises; see `Model::from_name`.
    pub names: &'static [&'static str],
    /// One-piece headset or neckband (single battery) rather than two buds and a case.
    pub single: bool,
    /// False: recognised, but Earshot sends it no commands.
    pub supported: bool,
    pub anc: Option<&'static AncCaps>,
    /// Equaliser presets; empty hides the equaliser.
    pub eq: &'static [EqPreset],
    pub in_ear: Show,
    pub low_lag: Show,
    pub settings: &'static Settings,
}

/// A recognised model, or the generic fallback for an id not in the table.
#[derive(Clone, Copy)]
pub struct Model(&'static ModelInfo);

impl Default for Model {
    fn default() -> Self {
        Model(&UNKNOWN)
    }
}
impl PartialEq for Model {
    fn eq(&self, o: &Model) -> bool {
        self.0.id == o.0.id
    }
}
impl Eq for Model {}
impl std::fmt::Debug for Model {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Model({})",
            if self.0.id.is_empty() { "?" } else { self.0.id }
        )
    }
}

impl std::ops::Deref for Model {
    type Target = ModelInfo;
    fn deref(&self) -> &ModelInfo {
        self.0
    }
}

/// Lower-case and drop a leading brand word so "Nothing Ear (2)" equals "Ear (2)".
fn norm(s: &str) -> String {
    let s = s.trim().to_lowercase();
    for brand in ["nothing ", "cmf "] {
        if let Some(rest) = s.strip_prefix(brand) {
            return rest.trim_start().to_owned();
        }
    }
    s
}

impl Model {
    /// Model id as the hex string the device reports (e.g. "B155").
    pub fn from_id(id: &str) -> Model {
        TABLE
            .iter()
            .find(|m| m.id.eq_ignore_ascii_case(id))
            .map_or_else(Model::default, Model)
    }
    /// Fallback from the Bluetooth device name: whole-name match, case-insensitive, so
    /// "Ear (2)" never catches "Ear (2) foo" and "Headphone (1)" never catches the Pro.
    /// ponytail: a few ids share a name (Ear (a), Buds Pro 2, Headphone (a)); the first
    /// wins until the device reports its real id.
    pub fn from_name(name: &str) -> Model {
        let n = norm(name);
        TABLE
            .iter()
            .find(|m| m.names.iter().any(|k| norm(k) == n))
            .map_or_else(Model::default, Model)
    }
    pub fn is_known(&self) -> bool {
        !self.0.id.is_empty()
    }
    pub fn has_dual(&self) -> bool {
        self.settings.dual
    }
    pub fn codecs(&self) -> &'static [Codec] {
        self.settings.codecs
    }
    pub fn has_find(&self) -> bool {
        self.settings.find
    }
    pub fn slots(&self) -> &'static [Slot] {
        self.settings.slots
    }
    /// True if the settings page has anything to show for this model.
    pub fn has_settings(&self) -> bool {
        self.has_dual() || !self.codecs().is_empty() || !self.slots().is_empty() || self.has_find()
    }
    /// Factory gesture list, written as one full set by "Reset to defaults".
    pub fn default_controls(&self) -> Vec<Control> {
        self.slots()
            .iter()
            .map(|s| Control {
                device: s.device,
                button: s.button,
                gesture: s.gesture,
                op: s.default,
            })
            .collect()
    }
}

use Anc::{Adaptive, High, Low, Mid};

static FULL: AncCaps = AncCaps {
    levels: &[Low, Mid, High, Adaptive],
    transparency: true,
    off: true,
};
static LOW_HIGH: AncCaps = AncCaps {
    levels: &[Low, High],
    transparency: true,
    off: true,
};
static LOW_MID_HIGH: AncCaps = AncCaps {
    levels: &[Low, Mid, High],
    transparency: true,
    off: true,
};
static HIGH_ONLY: AncCaps = AncCaps {
    levels: &[High],
    transparency: true,
    off: true,
};
static HIGH_NO_TRANSPARENCY: AncCaps = AncCaps {
    levels: &[High],
    transparency: false,
    off: true,
};

const EQ4: &[EqPreset] = &EqPreset::PICKABLE;
const EQ_INSTRUMENT: &[EqPreset] = &[
    EqPreset::Balanced,
    EqPreset::MoreBass,
    EqPreset::MoreTreble,
    EqPreset::Voice,
    EqPreset::NewInstrument,
];
/// Dirac-tuned models use another preset family that is not decoded yet.
const NO_EQ: &[EqPreset] = &[];

const fn m(
    id: &'static str,
    names: &'static [&'static str],
    anc: Option<&'static AncCaps>,
    eq: &'static [EqPreset],
    in_ear: Show,
    low_lag: Show,
) -> ModelInfo {
    ModelInfo {
        id,
        names,
        single: false,
        supported: true,
        anc,
        eq,
        in_ear,
        low_lag,
        settings: &NO_SETTINGS,
    }
}

use Show::{Always, IfAnswered as Ask, Never};

/// Id not in the table: today's generic layout, every control offered and probed.
static UNKNOWN: ModelInfo = m("", &[], Some(&FULL), EQ4, Always, Ask);

static TABLE: [ModelInfo; 28] = [
    // Verified on hardware.
    ModelInfo {
        settings: &EAR2,
        ..m("B155", &["Ear (2)"], Some(&FULL), EQ4, Never, Ask)
    },
    ModelInfo {
        single: true,
        settings: &HEADPHONE1,
        ..m(
            "B170",
            &["Nothing Headphone (1)"],
            Some(&FULL),
            EQ4,
            Always,
            Never,
        )
    },
    // Recognised, untested on hardware.
    m("B181", &["Nothing ear (1)"], Some(&LOW_HIGH), EQ4, Ask, Ask),
    m(
        "B157",
        &["Ear (Stick)"],
        Some(&HIGH_NO_TRANSPARENCY),
        EQ4,
        Ask,
        Ask,
    ),
    m("B162", &["Nothing Ear (a)"], Some(&FULL), EQ4, Ask, Ask),
    m("B183", &[], Some(&FULL), EQ4, Ask, Ask),
    m("B171", &["Nothing Ear"], Some(&FULL), EQ4, Ask, Ask),
    m("B173", &["Nothing Ear (3)"], Some(&FULL), EQ4, Ask, Ask),
    m("B201", &[], Some(&FULL), EQ4, Ask, Ask),
    m("B190", &["Nothing Ear (3a)"], Some(&FULL), EQ4, Ask, Ask),
    m("B174", &["Nothing Ear (open)"], None, EQ4, Never, Ask),
    m("B191", &["Nothing Ear Note"], None, EQ4, Ask, Ask),
    ModelInfo {
        single: true,
        ..m(
            "B192",
            &["Nothing Headphone (1) Pro"],
            Some(&FULL),
            EQ_INSTRUMENT,
            Ask,
            Ask,
        )
    },
    ModelInfo {
        single: true,
        ..m(
            "B186",
            &["Nothing Headphone (a)"],
            Some(&FULL),
            EQ4,
            Never,
            Ask,
        )
    },
    ModelInfo {
        single: true,
        ..m("B198", &[], Some(&FULL), EQ4, Never, Ask)
    },
    m("B163", &["Buds Pro"], Some(&LOW_MID_HIGH), EQ4, Ask, Ask),
    ModelInfo {
        single: true,
        ..m("B164", &["Neckband Pro"], Some(&FULL), EQ4, Never, Ask)
    },
    m("B168", &["CMF Buds"], Some(&HIGH_ONLY), NO_EQ, Ask, Ask),
    m("B172", &["CMF Buds Pro 2"], Some(&FULL), NO_EQ, Ask, Ask),
    m("B187", &[], Some(&FULL), NO_EQ, Ask, Ask),
    ModelInfo {
        single: true,
        ..m(
            "B175",
            &["CMF Headphone Pro"],
            Some(&FULL),
            NO_EQ,
            Never,
            Ask,
        )
    },
    m("B179", &["CMF Buds 2"], Some(&FULL), NO_EQ, Ask, Ask),
    m("B184", &["CMF Buds 2 Plus"], Some(&FULL), NO_EQ, Ask, Ask),
    m(
        "B185",
        &["CMF Buds 2a"],
        Some(&HIGH_ONLY),
        NO_EQ,
        Never,
        Ask,
    ),
    m("B189", &["CMF Clip Pro"], None, NO_EQ, Never, Ask),
    m("B193", &["CMF Buds Neo"], Some(&FULL), NO_EQ, Never, Ask),
    // Speakers: recognised, no commands sent.
    ModelInfo {
        single: true,
        supported: false,
        ..m("E494", &["CMF Speaker S"], None, NO_EQ, Never, Never)
    },
    ModelInfo {
        single: true,
        supported: false,
        ..m("E495", &["CMF Speaker M"], None, NO_EQ, Never, Never)
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_known() {
        for (i, a) in TABLE.iter().enumerate() {
            assert!(Model::from_id(a.id).is_known());
            assert!(TABLE[i + 1..].iter().all(|b| b.id != a.id), "{}", a.id);
        }
        assert!(!Model::from_id("B999").is_known());
        assert!(!Model::from_id("").is_known());
    }

    #[test]
    fn names_match_whole_name_only() {
        let id = |n| Model::from_name(n).id;
        assert_eq!(id("Ear (2)"), "B155");
        assert_eq!(id("Nothing Ear (2)"), "B155");
        assert_eq!(id("NOTHING EAR (2)"), "B155");
        assert_eq!(id("Ear (2) something"), "");
        assert_eq!(id("Headphone (1)"), "B170");
        assert_eq!(id("Nothing Headphone (1) Pro"), "B192");
        assert_eq!(id("Nothing Headphone (1)"), "B170");
        assert_eq!(id("Nothing Ear"), "B171");
        assert_eq!(id("Nothing Ear (a)"), "B162");
        assert_eq!(id("Nothing Ear (3a)"), "B190");
        assert_eq!(id("Nothing Ear (3)"), "B173");
        assert_eq!(id("Buds Pro"), "B163");
        assert_eq!(id("CMF Buds Pro 2"), "B172");
        assert_eq!(id("other"), "");
        assert_eq!(id(""), "");
    }

    #[test]
    fn table_is_consistent() {
        for t in &TABLE {
            if let Some(a) = t.anc {
                assert!(!a.levels.is_empty(), "{}", t.id);
            }
            if !t.supported {
                assert!(t.anc.is_none() && !t.in_ear.asks() && !t.low_lag.asks());
            }
        }
    }

    /// Ear (2) and Headphone (1) were verified on hardware; their layout must not drift.
    #[test]
    fn verified_models_unchanged() {
        for (id, single, in_ear, low_lag) in [
            ("B155", false, Show::Never, Show::IfAnswered),
            ("B170", true, Show::Always, Show::Never),
        ] {
            let m = Model::from_id(id);
            let a = m.anc.unwrap();
            assert_eq!(a.levels, [Anc::Low, Anc::Mid, Anc::High, Anc::Adaptive]);
            assert!(a.transparency && a.off && m.supported);
            assert_eq!(m.eq, EqPreset::PICKABLE);
            assert_eq!((m.single, m.in_ear, m.low_lag), (single, in_ear, low_lag));
        }
        // Unknown ids keep the generic layout.
        let u = Model::default();
        assert_eq!(u.anc.unwrap().levels.len(), 4);
        assert_eq!((u.in_ear, u.low_lag), (Show::Always, Show::IfAnswered));
    }

    /// Dual, codec, controls and find stay on Ear (2) and Headphone (1) only.
    #[test]
    fn settings_only_on_verified_models() {
        for t in &TABLE {
            let m = Model::from_id(t.id);
            assert_eq!(
                m.has_settings(),
                matches!(t.id, "B155" | "B170"),
                "{}",
                t.id
            );
        }
        assert!(!Model::default().has_settings());
        let (ear, hp) = (Model::from_id("B155"), Model::from_id("B170"));
        assert!(ear.has_dual() && !ear.has_find() && ear.slots().len() == 8);
        assert_eq!(ear.codecs(), [Codec::Aac, Codec::Lhdc]);
        assert!(hp.has_dual() && hp.has_find() && hp.slots().len() == 3);
        assert_eq!(hp.codecs(), [Codec::Aac, Codec::Ldac]);
    }
}
