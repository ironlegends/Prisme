//! Identifiants de l’ancien format de profil. Aucune logique de détection.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Title {
    #[serde(rename = "Grand Theft Auto V Legacy")]
    Gta,
    #[serde(rename = "Hogwarts Legacy")]
    Hogwarts,
    #[serde(rename = "MECCHA CHAMELEON")]
    Meccha,
    Palworld,
    #[serde(rename = "Stardew Valley")]
    Stardew,
    Warframe,
}
