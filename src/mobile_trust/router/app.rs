//! Actions de l’app du téléphone. Le bureau les exécute dans la même file que les lumières.
use super::*;
use crate::monitor::apps::{Kind, Measure};
use serde_json::Value;

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub(crate) enum Do {
    Catalogue {},
    Frames {
        scenes: Vec<usize>,
        #[serde(default)]
        slots: Vec<usize>,
        #[serde(default)]
        from: f32,
        w: usize,
        h: usize,
        count: usize,
    },
    Effect {
        scene: usize,
    },
    Navigate {
        to: Step,
    },
    Freeze {
        on: bool,
    },
    Tune {
        name: Knob,
        value: u8,
    },
    Color {
        slot: usize,
        value: String,
    },
    Palette {
        value: usize,
    },
    Orientation {
        vertical: bool,
    },
    Favorite {
        scene: usize,
        on: bool,
    },
    Profiles {},
    Profile {
        slot: usize,
    },
    Library {
        of: Option<Seen>,
        edit: Edit,
    },
    Identify {
        device: Option<String>,
    },
    Only {
        device: Option<String>,
    },
    Sync {
        to: Output,
    },
    System {},
    /// Les plus gros utilisateurs d’une mesure, maintenant ou à un instant de la courbe.
    Apps {
        sort: Measure,
        group: Option<Kind>,
        at: Option<u64>,
        #[serde(default)]
        all: bool,
    },
    App {
        id: u32,
        process: Option<u32>,
        at: Option<u64>,
    },
    Icons {
        apps: Vec<u32>,
    },
    #[cfg_attr(not(prisme_live), allow(dead_code))]
    Cooling {
        base: String,
        change: Cooling,
    },
    Rules {},
    Macros {
        of: Option<Spot>,
        edit: Macro,
    },
    Session {
        on: bool,
    },
    Test {
        rule: usize,
    },
    Halt {},
    Phones {},
    Revoke {
        phone: Uuid,
    },
    Relink {},
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Step {
    Next,
    Previous,
    Shuffle,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Knob {
    Speed,
    Display,
    Smoothing,
    Blur,
    Cold,
    Hot,
    Visual,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Output {
    Start,
    Pause,
    Resume,
    Stop,
}

/// Le profil visé, tel que le téléphone l’affiche.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Seen {
    pub slot: usize,
    pub was: String,
}

/// Un seul changement à la fois. « New » copie le profil visé, ou à défaut la scène en cours.
/// Les quatre derniers ne visent aucun profil. Importer et exporter restent sur le PC.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub(crate) enum Edit {
    New { name: String },
    Rename { name: String },
    Replace {},
    Remove {},
    Include { on: bool },
    Startup { on: bool },
    Example { index: u32 },
    Play { on: bool },
    Every { seconds: u64 },
    Shuffle { on: bool },
}

/// La règle visée, ou à défaut sa couche, telle que le téléphone l’affiche.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Spot {
    pub layer: usize,
    pub rule: Option<usize>,
    pub was: String,
}

/// Un seul changement à la fois. « Save » remplace la règle visée ou l’ajoute à sa couche, « Create » ne vise rien.
/// Les trois derniers visent une couche. Combiner, importer et exporter restent sur le PC.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub(crate) enum Macro {
    Save { rule: Box<crate::rules::Rule> },
    Enable { on: bool },
    Remove {},
    Create { name: String, preset: Option<usize> },
    Rename { name: String },
    Use {},
    Drop {},
}

/// Un seul réglage à la fois. « Points » remplace une courbe entière, « was » étant celle que le téléphone affiche.
/// Les limites et l’étalonnage restent sur le PC.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
#[cfg_attr(not(prisme_live), allow(dead_code))]
pub(crate) enum Cooling {
    Auto {
        output: usize,
    },
    Manual {
        output: usize,
        value: u8,
    },
    Curve {
        output: usize,
        curve: usize,
    },
    Probe {
        curve: usize,
        source: Probe,
    },
    Points {
        curve: usize,
        was: Vec<[u8; 2]>,
        points: Vec<[u8; 2]>,
    },
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Probe {
    Cpu,
    Gpu,
    Max,
}

impl Do {
    pub(super) fn right(&self) -> Right {
        match self {
            Self::Catalogue {}
            | Self::Frames { .. }
            | Self::Profiles {}
            | Self::System {}
            | Self::Apps { .. }
            | Self::App { .. }
            | Self::Icons { .. }
            | Self::Rules {} => Right::Read,
            _ => Right::Devices,
        }
    }
}

impl Mutable {
    // Le verrou d’accès est déjà tenu : ces actions ne passent pas par le fil du bureau.
    pub(super) fn phones(&mut self, me: Uuid, action: &Do, now: Host) -> Option<Outcome<Value>> {
        // Le ticket peut avoir été accordé juste avant la fin de session du PC.
        if crate::desktop::PHONE_SESSION.admit(()).is_none() {
            return Some(Err(Denied::Inactive));
        }
        if matches!(action, Do::Relink {}) {
            return Some(self.invites.relink(me, now).map(|()| json!({})));
        }
        let trust = &mut self.trust;
        if let Do::Revoke { phone } = action {
            if *phone == me {
                return Some(Err(Denied::Conflict));
            }
            if let Err(error) = trust.revoke_local(*phone) {
                return Some(Err(error));
            }
        } else if !matches!(action, Do::Phones {}) {
            return None;
        }
        let phones: Vec<_> = trust
            .registry
            .grants
            .iter()
            .filter(|(_, grant)| grant.valid(now.unix))
            .map(|(id, grant)| {
                let seen = trust.seen.get(id).map(|at| now.unix.saturating_sub(*at));
                json!({"id":id,"name":grant.name,"self":*id==me,"approved":grant.issued,
                    "seen":seen,"control":grant.scope.devices,
                    // Un accès à l’éclairage reste valable jusqu’à sa révocation.
                    "expires":(!grant.scope.devices).then(|| grant.issued.saturating_add(GRANT_SECS))})
            })
            .collect();
        Some(Ok(json!({"phones":phones})))
    }
}

#[test]
fn a_read_only_phone_cannot_change_a_rule_and_the_longest_one_fits() {
    let step = r#"{"action":{"Scene":249},"delay_ms":60000,"condition":{"BrightnessAtLeast":100},"join":{"And":{"BrightnessAtLeast":100}},"counter":{"Set":100},"variable":"B"}"#;
    let first = &step[r#"{"action":{"Scene":249},"#.len()..step.len() - 1];
    let then = vec![step; 31].join(",");
    let (name, value) = ("界".repeat(32), "界".repeat(251));
    let rule = format!(
        r#"{{"name":"{name}","trigger":"Foreground","value":"{value}.exe","action":{{"Scene":249}},"enabled":false,"program":{{"repeat":8,{first},"then":[{then}]}}}}"#
    );
    let action = format!(
        r#"{{"kind":"macros","of":{{"layer":1023,"rule":4095,"was":"0123456789abcdef"}},"edit":{{"kind":"save","rule":{rule}}}}}"#
    );
    // Il reste 128 octets pour l’identifiant et la langue du téléphone.
    assert!(action.len() + 128 <= body_limit("lights/app").unwrap());
    let action: Do = serde_json::from_str(&action).unwrap();
    assert!(matches!(action.right(), Right::Devices));
}

#[test]
fn a_read_only_phone_cannot_change_a_curve_and_only_whole_numbers_fit() {
    let action = |points: &str| {
        let change =
            format!(r#"{{"kind":"points","curve":2,"was":[[30,0],[80,100]],"points":{points}}}"#);
        serde_json::from_str::<Do>(&format!(
            r#"{{"kind":"cooling","base":"0123456789abcdef","change":{change}}}"#
        ))
    };
    assert!(matches!(
        action("[[30,10],[80,100]]").unwrap().right(),
        Right::Devices
    ));
    for bad in [
        "[[30,10.5]]",
        "[[30,-1]]",
        "[[30,256]]",
        "[[30]]",
        "[[30,10,1]]",
        "null",
    ] {
        assert!(action(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_read_only_phone_cannot_change_a_profile() {
    for edit in [
        r#"{"kind":"new","name":"Mer"}"#,
        r#"{"kind":"remove"}"#,
        r#"{"kind":"play","on":true}"#,
    ] {
        let of = r#"{"slot":4,"was":"0123456789abcdef"}"#;
        let action = format!(r#"{{"kind":"library","of":{of},"edit":{edit}}}"#);
        let action: Do = serde_json::from_str(&action).unwrap();
        assert!(matches!(action.right(), Right::Devices));
    }
}
