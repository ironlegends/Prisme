//! Copie de secours des réglages numériques du poste, sans identifiant brut.
pub(crate) mod snapshots;
use crate::{govee::Config, profile::Profile};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Backup {
    version: u8,
    pub profile: Profile,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub govee: Option<Config>,
}

pub(crate) const MISSING: &str = "Profil local profile.json absent";
impl Backup {
    pub fn export() -> Result<serde_json::Value, String> {
        let mut profile = crate::profile::installed()?;
        // Direct-mode warnings describe the source. Never persist free-form messages.
        profile.warnings.clear();
        let govee = Config::optional_installed()?;
        let version = if profile.zones.len() == 16 && govee.is_some() {
            1
        } else {
            2
        };
        let saved = Self {
            version,
            profile,
            govee,
        };
        saved.validate()?;
        serde_json::to_value(&saved).map_err(|_| "Profil local invalide".into())
    }
    pub fn read() -> Result<Self, String> {
        let path = std::env::current_exe()
            .map_err(|_| "Lecture du profil local impossible")?
            .with_file_name("profile.json");
        let bytes = crate::local_file::read_optional(&path, ".json", 32768)
            .map_err(|_| "Lecture du profil local impossible")?
            .ok_or(MISSING)?;
        Self::parse(&bytes)
    }
    fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > 32768 {
            return Err("Profil local invalide".into());
        }
        let saved: Self = serde_json::from_slice(bytes).map_err(|_| "Profil local invalide")?;
        saved.validate()?;
        Ok(saved)
    }
    fn validate(&self) -> Result<(), String> {
        let shape = match self.version {
            1 => self.profile.zones.len() == 16 && self.govee.is_some(),
            2 => !self.profile.zones.is_empty() || self.govee.is_some(),
            _ => false,
        };
        if !shape || !self.profile.portable() || self.govee.as_ref().is_some_and(|g| !g.valid()) {
            return Err("Profil de secours incompatible ou incomplet".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sparse() -> serde_json::Value {
        serde_json::json!({
            "version":2,
            "profile":{"fps":20,"display":1,"brightness":80,"smoothing":50,"blur":4,
                "zones":{"keyboard":{"x":0.0,"y":20.0,"sx":2.0,"sy":1.0,"degrees":90.0,"enabled":true,"count":0}},
                "warnings":[]}
        })
    }
    #[test]
    fn portable_profile_preserves_only_the_available_zones() {
        let backup = Backup::parse(&serde_json::to_vec(&sparse()).unwrap()).unwrap();
        assert_eq!(crate::engine::Layout::new(&backup.profile).count(), 112);
        assert_eq!(serde_json::to_value(backup).unwrap(), sparse());
    }
    #[test]
    fn partial_backups_do_not_weaken_shape_or_legacy_checks() {
        use serde_json::json;
        for (path, bad) in [
            ("/version", json!(1)),
            ("/version", json!(3)),
            ("/profile/zones", json!({})),
            ("/profile/zones/keyboard/count", json!(111)),
            ("/profile/zones/keyboard/sy", json!(0)),
            ("/profile/brightness", json!(101)),
            ("/profile/warnings", json!(["name"])),
        ] {
            let mut v = sparse();
            *v.pointer_mut(path).unwrap() = bad;
            assert!(
                Backup::parse(&serde_json::to_vec(&v).unwrap()).is_err(),
                "{path}"
            );
        }
        let mut v = sparse();
        v["profile"]["zones"]["unverified"] = v["profile"]["zones"]["keyboard"].clone();
        assert!(Backup::parse(&serde_json::to_vec(&v).unwrap()).is_err());
        let mut v = sparse();
        v["govee"] =
            json!({"brightness":100,"areas":vec![[0,0,1,1];10],"fingerprint":vec![0u8;32]});
        assert!(Backup::parse(&serde_json::to_vec(&v).unwrap()).is_err());
    }
    #[test]
    fn rejects_untrusted_profile() {
        assert!(Backup::parse(b"{}").is_err());
        assert!(Backup::parse(&vec![0; 33000]).is_err());
    }
    #[test]
    #[ignore = "read local profiles and verify the digital copy without writing"]
    fn personal_roundtrip() -> Result<(), String> {
        let mut data = Backup::export()?;
        let saved = Backup::parse(&serde_json::to_vec(&data).unwrap())?;
        assert_eq!(saved.profile.zones.len(), 16);
        assert_eq!(saved.version, 1);
        assert_eq!(
            saved.govee.unwrap().areas,
            Config::optional_installed()?.unwrap().areas
        );
        assert!(data["govee"].get("mac").is_none());
        assert!(data["govee"].get("id").is_none());
        for (path, bad) in [
            ("/profile/fps", 0),
            ("/profile/blur", 255),
            ("/govee/areas/3/2", 400),
            ("/profile/zones/board3/count", 80),
        ] {
            let v = data.pointer_mut(path).unwrap();
            let original = v.take();
            *v = bad.into();
            assert!(Backup::parse(&serde_json::to_vec(&data).unwrap()).is_err());
            *data.pointer_mut(path).unwrap() = original;
        }
        Ok(())
    }
}
