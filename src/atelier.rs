//! Petites scènes animées du vivant et de l’artisanat, à deux pigments indépendants.
use crate::art::{glow as fade, length as len, turn, wave};
use crate::engine::Color;
use std::f32::consts::{PI, TAU};
mod living;
mod objects;
use living::*;
use objects::*;

// Une seule entrée par scène maintient les noms, les palettes et l’ordre du catalogue ensemble.
macro_rules! gallery {
    ($($id:ident, $label:literal, $first:literal, $second:literal, $draw:ident;)*) => {
        $crate::art::catalogue! {
            Pattern, pub ALL, 60;
            $($id, $label, $first, $second;)*
        }

        impl Pattern {
            pub fn color(self, x: f32, y: f32, t: f32, a: Color, b: Color) -> Color {
                // Unité de dessin = hauteur du canevas. Origine au centre de la bande.
                let x = (x - 0.5) * 1.6;
                let y = y - 0.5;
                let (u, v) = match self { $(Self::$id => $draw(x,y,t),)* };
                std::array::from_fn(|i| (a[i] as f32 * u + b[i] as f32 * v) as u8)
            }
        }
    }
}

gallery! {
    Fern, "Crosse de fougère", 0x39e993, 0xf2e577, fern;
    Dandelion, "Aigrettes", 0x79caff, 0xfff0be, dandelion;
    Kelp, "Laminaires", 0x1388b7, 0x65ffad, kelp;
    Sprouts, "Germination", 0x95ef4e, 0xff9847, sprouts;
    Mushroom, "Sous les chapeaux", 0xfc5263, 0xffdc9f, mushroom;
    Monstera, "Feuille ajourée", 0x12c477, 0xc4ff8c, monstera;
    Wheat, "Épis au vent", 0xf2a533, 0xfff7aa, wheat;
    Citrus, "Agrumes", 0xff7435, 0xefff7d, citrus;
    Cherry, "Cerises", 0xff235a, 0xa4ed64, cherry;
    Cactus, "Cactus en fleurs", 0x23d395, 0xff579c, cactus;
    Jellyfish, "Méduse", 0xa475ff, 0x4bf9ff, jellyfish;
    Shoal, "Banc de poissons", 0x20cbd5, 0xffb657, shoal;
    Ray, "Raie manta", 0x4779e8, 0x6cffdf, ray;
    Caterpillar, "Chenille", 0xa4ed39, 0xff939e, caterpillar;
    Snail, "Escargot", 0xf7ae42, 0xa7d4ff, snail;
    Frog, "Yeux de grenouille", 0x79d845, 0xf9dd49, frog;
    Owl, "Grand-duc", 0xb570db, 0xffad37, owl;
    Ladybug, "Coccinelle", 0xff3946, 0x80f4cc, ladybug;
    Flock, "Envol", 0x7196ff, 0xffd295, flock;
    Paw, "Petits pas", 0xef9668, 0xffd7f0, paw;
    Amoeba, "Amibe", 0x00bcad, 0xee83ff, amoeba;
    Mitosis, "Division cellulaire", 0x845aff, 0x75ffff, mitosis;
    Bacilli, "Bacilles", 0x20eac8, 0xff698a, bacilli;
    Neuron, "Synapse", 0x6585ff, 0xffb473, neuron;
    Anemone, "Anémone de mer", 0xf251a9, 0xffbb4d, anemone;
    Iris, "Iris vivant", 0x18baae, 0xfece5d, iris;
    Plankton, "Plancton", 0x2d7bfa, 0x52ffe2, plankton;
    Feather, "Plume au vent", 0x42bdec, 0xfdd8ed, feather;
    Scales, "Écailles nacrées", 0x8854e0, 0x78f6ff, scales;
    Coral, "Coraux", 0xff734b, 0xffc3e5, coral;

    Yarn, "Pelote de laine", 0xff649a, 0xf6be87, yarn;
    Knitting, "Point de jersey", 0x6654ff, 0xff8ac3, knitting;
    Embroidery, "Point de croix", 0xed3e76, 0x60d3ff, embroidery;
    Zipper, "Fermeture éclair", 0x638cfa, 0xffcd79, zipper;
    Buttons, "Boutons cousus", 0xfa8339, 0x8ae3d8, buttons;
    Scissors, "Ciseaux", 0xf14868, 0x8fdbff, scissors;
    Brush, "Coup de pinceau", 0xff7b39, 0xf571de, brush;
    Ink, "Encre sur papier", 0x6249d3, 0x40d4ff, ink;
    Kiln, "Tour de potier", 0xd35f46, 0xffce81, kiln;
    Glass, "Verre soufflé", 0xf87843, 0xffe796, glass;
    Vinyl, "Sillon vinyle", 0x6879db, 0xff5694, vinyl;
    Harp, "Harpe", 0xf8b636, 0xb397ff, harp;
    Drum, "Caisse claire", 0xf63e55, 0xffd89c, drum;
    Notes, "Portée dansante", 0x728be1, 0xffad55, notes;
    Accordion, "Accordéon", 0xd74964, 0xffda7e, accordion;
    Bells, "Carillon", 0x4bc9ff, 0xffd54d, bells;
    Brass, "Trompette", 0xee9142, 0xffea98, brass;
    RecordTape, "Cassette audio", 0xb35aee, 0x50f4e1, tape;
    Book, "Pages au vent", 0x6b63f9, 0xfdf8cb, book;
    Pencil, "Crayon vagabond", 0xffaf27, 0x79cfff, pencil;
    Envelope, "Courrier", 0x65bdff, 0xff5575, envelope;
    Kite, "Cerf-volant", 0xff5f49, 0xffdc66, kite;
    Parasol, "Ombrelle", 0xf74385, 0x9e86ff, parasol;
    Fan, "Éventail", 0xef4364, 0xffce80, fan;
    Balloons, "Ballons de fête", 0xfa529b, 0x62cffa, balloons;
    Hat, "Chapeau magique", 0xb258ff, 0xffbc6a, hat;
    Tea, "Thé fumant", 0xff8a47, 0xffd69d, tea;
    IceCream, "Cornet glacé", 0xff72ac, 0xffc072, ice_cream;
    Candy, "Bonbon emballé", 0xff477f, 0x55efcb, candy;
    Cake, "Gâteau de fête", 0xfb6fab, 0xffd457, cake;
}

type Ink = (f32, f32);

fn tile(x: f32, p: f32) -> f32 {
    x - (x / p).round() * p
}

fn fill(d: f32) -> f32 {
    (0.5 - 39. * d).clamp(0., 1.)
}

fn line(d: f32, w: f32) -> f32 {
    fill(d.abs() - w)
}

fn oval(x: f32, y: f32, w: f32, h: f32) -> f32 {
    fill((len(x / w, y / h) - 1.) * w.min(h))
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> f32 {
    fill((x.abs() - w).max(y.abs() - h))
}

fn segment(x: f32, y: f32, u: f32, v: f32) -> f32 {
    let t = ((x * u + y * v) / (u * u + v * v).max(0.00001)).clamp(0., 1.);
    len(x - t * u, y - t * v)
}

#[cfg(test)]
mod tests;
