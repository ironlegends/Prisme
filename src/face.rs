//! Schéma des cadrans historiques. Conservé sans rendu ni exécution.
use serde::{Deserialize, Serialize};

const MAX_BLOCKS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Block {
    Clock,
    Analog,
    Calendar,
    Cpu,
    Ram,
    RamUsed,
    Gpu,
    GpuTemp,
    GpuPower,
    Canvas,
    Spectrum,
    Counters,
    Media,
    Empty,
    GpuFans,
    Vram,
    GpuClock,
    MemoryClock,
    MemoryLoad,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    Grid,
    Columns,
    Spotlight,
    Banner,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "SavedFace")]
pub struct Face {
    pub blocks: Vec<Block>,
    pub layout: Layout,
}

// L’absence de disposition caractérise les profils 0.2, strictement à quatre blocs.
#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum SavedFace {
    Variable { blocks: Vec<Block>, layout: Layout },
    Legacy { blocks: [Block; 4] },
}

impl TryFrom<SavedFace> for Face {
    type Error = &'static str;
    fn try_from(raw: SavedFace) -> Result<Self, Self::Error> {
        let face = match raw {
            SavedFace::Variable { blocks, layout } => Self { blocks, layout },
            SavedFace::Legacy { blocks } => Self {
                blocks: blocks.to_vec(),
                layout: Layout::Grid,
            },
        };
        face.valid()
            .then_some(face)
            .ok_or("Cadran vide ou trop de blocs")
    }
}

impl Face {
    pub fn valid(&self) -> bool {
        (1..=MAX_BLOCKS).contains(&self.blocks.len())
            && self.blocks.iter().any(|&b| b != Block::Empty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_layout_round_trips_and_rejects_unrecognized_data() {
        let raw = r#"{"blocks":["media","calendar","gpu_temp","canvas"]}"#;
        let face: Face = serde_json::from_str(raw).unwrap();
        assert!(face.valid());
        assert_eq!(face.layout, Layout::Grid);
        assert_eq!(
            face.blocks,
            [Block::Media, Block::Calendar, Block::GpuTemp, Block::Canvas]
        );
        let encoded = serde_json::to_vec(&face).unwrap();
        assert_eq!(serde_json::from_slice::<Face>(&encoded).unwrap(), face);
        for bad in [
            raw.replace("media", "command"),
            raw.replace("\"calendar\",", ""),
            raw.replace("}", ",\"command\":1}"),
        ] {
            assert!(serde_json::from_str::<Face>(&bad).is_err());
        }
    }

    #[test]
    fn accepts_one_to_twelve_blocks_and_rejects_unsafe_or_empty_imports() {
        for n in 0..=13 {
            let raw = serde_json::json!({"layout":"grid","blocks":vec!["cpu";n]});
            let face = serde_json::from_value::<Face>(raw);
            assert_eq!(face.is_ok(), (1..=12).contains(&n), "{n} blocs");
            if let Ok(face) = face {
                assert!(face.valid());
                let value = serde_json::to_value(&face).unwrap();
                assert_eq!(serde_json::from_value::<Face>(value).unwrap(), face);
            }
        }
        for raw in [
            r#"{"layout":"grid","blocks":["empty"]}"#,
            r#"{"layout":"script","blocks":["cpu"]}"#,
            r#"{"layout":"grid","blocks":["cpu"],"command":0}"#,
        ] {
            assert!(serde_json::from_str::<Face>(raw).is_err());
        }
    }
}
