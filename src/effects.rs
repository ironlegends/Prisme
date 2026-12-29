//! Portable layer programs. They do not contain authorizations.
use crate::{
    local_file,
    studio::layers::{Layer, MAX_LAYERS},
};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const PACK: &str = ".prisme-fx.json";
const VERSION: &str = "prisme.fx.v1";
const LIMIT: u64 = 256 * 1024;
const INVALID: &str = "Fichier incompatible.";
const WRITE: &str = "Choisis un nouveau nom de fichier.";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Pack {
    format: String,
    layers: Vec<Layer>,
}

fn decode(bytes: &[u8]) -> Result<Vec<Layer>, String> {
    if bytes.len() as u64 > LIMIT {
        return Err(INVALID.into());
    }
    let pack: Pack = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    if pack.format != VERSION
        || !(1..=MAX_LAYERS).contains(&pack.layers.len())
        || !pack.layers.iter().all(Layer::valid)
    {
        return Err(INVALID.into());
    }
    Ok(pack.layers)
}
pub fn import(path: &Path) -> Result<Vec<Layer>, String> {
    decode(&local_file::read(path, PACK, LIMIT).map_err(|_| INVALID)?)
}
pub fn export(path: &Path, layers: &[Layer]) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(&Pack {
        format: VERSION.into(),
        layers: layers.to_vec(),
    })
    .map_err(|_| INVALID)?;
    decode(&bytes)?;
    local_file::write_new(path, PACK, &bytes).map_err(|_| WRITE.into())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::modulation::{Link, MAX_LINKS};
    use serde_json::json;

    #[test]
    fn never_import_device_choices_or_source_consent_with_an_effect() {
        let mut layer = Layer {
            links: vec![Link::default()],
            ..Layer::default()
        };
        let mut pack = json!({"format":VERSION,"layers":[layer]});
        let input = serde_json::to_vec(&pack).unwrap();
        assert_eq!(decode(&input).unwrap(), vec![layer.clone()]);
        for (key, value) in [
            ("scene", json!("Audio")),
            ("script", json!("ignored")),
            ("outputs", json!(true)),
            ("format", json!("v999")),
        ] {
            let mut bad = pack.clone();
            bad[key] = value;
            assert!(decode(&serde_json::to_vec(&bad).unwrap()).is_err());
        }
        for bad in [vec![], vec![layer.clone(); MAX_LAYERS + 1]] {
            pack["layers"] = json!(bad);
            assert!(decode(&serde_json::to_vec(&pack).unwrap()).is_err());
        }
        layer.links = vec![Link::default(); MAX_LINKS + 1];
        pack["layers"] = json!([layer]);
        assert!(decode(&serde_json::to_vec(&pack).unwrap()).is_err());
    }

    #[test]
    fn export_is_non_destructive_and_portable() {
        let dir = std::env::temp_dir().join(format!(
            "Prisme-test-fx-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("night.prisme-fx.json");
        let layer = Layer {
            links: vec![Link::default()],
            ..Layer::default()
        };
        export(&path, std::slice::from_ref(&layer)).unwrap();
        assert!(export(&path, &[Layer::default()]).is_err());
        assert_eq!(import(&path).unwrap(), vec![layer]);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
