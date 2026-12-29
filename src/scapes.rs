//! Paysages et phénomènes célestes pour la toile 160 × 100.
use crate::art::{length as len, wave};
use crate::engine::Color;

mod land;
mod space;
mod weather;

crate::art::catalogue! {
    Pattern, pub ALL, 60;
    Lighthouse, "Feu du large", 0x278aff, 0xffda70;
    Flats, "Marée basse", 0x28d6d7, 0xff9b6a;
    Lagoon, "Atoll", 0x1772d3, 0x66ffce;
    Cliff, "Porte marine", 0x663acb, 0xff975e;
    Breaker, "Déferlante", 0x0859ce, 0x76fff7;
    Fjord, "Fjord", 0x3059c0, 0x6affc1;
    Falls, "Grande cascade", 0x116991, 0xb2fdf5;
    River, "Méandres", 0x56bb76, 0x78dfff;
    Terrace, "Rizières", 0x008d8f, 0xc3fc68;
    Canyon, "Gorges rouges", 0xdd4154, 0xffce75;
    Volcano, "Volcan", 0x5b49bc, 0xff572c;
    Salt, "Salines", 0xd253ae, 0xffca8f;
    Dunes, "Dunes", 0x9e3a7a, 0xffbf5a;
    Pyramids, "Gizeh", 0x6341cf, 0xffb74d;
    Mesa, "Val des buttes", 0xce395e, 0xffcb82;
    Karst, "Pitons de jade", 0x0ca581, 0xfeeb96;
    Glacier, "Faille de glace", 0x3e5cdf, 0x9affff;
    Geyser, "Geyser", 0x2db6ce, 0xedffb6;
    Cave, "Stalactites", 0x7644b6, 0x49eeff;
    Floes, "Banquise", 0x3875db, 0xbffefa;
    Bridge, "Pont suspendu", 0x536bea, 0xff9a45;
    Viaduct, "Viaduc", 0x7448a9, 0xffbb7a;
    Pagoda, "Pagode", 0xc93066, 0xffcb80;
    Cathedral, "Flèches gothiques", 0x4752ba, 0xffbb4c;
    Castle, "Citadelle", 0x9250cc, 0xffae58;
    Theatre, "Amphithéâtre", 0xd23948, 0xffd48a;
    Canal, "Grand canal", 0x037eae, 0xff8878;
    Rooftops, "Toits de zinc", 0x498fcb, 0xffaaa6;
    Pier, "Jetée", 0x1464b5, 0xffcb72;
    Harbor, "Quais", 0x794ecd, 0x55ecd7;

    MilkyWay, "Voie lactée", 0x6955ed, 0xffc9ad;
    Dipper, "Grande Ourse", 0x2472eb, 0x9ffeff;
    Meteors, "Perséides", 0x3f3bbb, 0xff925b;
    Nebula, "Nébuleuse", 0xc0328b, 0x42e4fc;
    Galaxy, "Galaxie de profil", 0x9e48d7, 0xffd5b4;
    Gravity, "Trou noir", 0xf34b2f, 0xffe3a0;
    Binary, "Étoile double", 0x45bfff, 0xff8623;
    Cluster, "Amas globulaire", 0x7968fb, 0xffce98;
    Pulsar, "Pulsar", 0x4673ef, 0x55fff4;
    Supernova, "Supernova", 0xc43495, 0xffbc49;
    Asteroids, "Astéroïdes", 0x4750a7, 0xf68a56;
    Jovian, "Grande Tache rouge", 0xffbc7a, 0xcf3045;
    Craters, "Mer lunaire", 0x6161bf, 0xb4e4ff;
    Sun, "Protubérances", 0xf73626, 0xffd038;
    Earth, "Planète bleue", 0x2088ed, 0x6aefaf;
    Trails, "Filé d’étoiles", 0x5358df, 0xffc994;
    Cumulus, "Cumulus", 0x1593e5, 0xffdfcb;
    Cirrus, "Cirrus", 0x4e5cce, 0xff9bba;
    Mammatus, "Mammatus", 0x632d94, 0xff8a67;
    Rainbow, "Après la pluie", 0x3b83ef, 0xff4675;
    Tornado, "Tornade", 0x824eb2, 0xffb36b;
    Thunder, "Orage lointain", 0x732bc2, 0x85e7ff;
    Snow, "Poudrerie", 0x387bef, 0xbaf5ff;
    Inversion, "Mer de nuages", 0x5d47c4, 0xffb899;
    Dust, "Mur de sable", 0x9d4b52, 0xffc368;
    Hail, "Grêle", 0x4a54ac, 0x96ffe5;
    Virga, "Virga", 0x8052c8, 0xff8d76;
    Sundogs, "Parhélies", 0x3e80db, 0xffba66;
    Lenticular, "Nuages lenticulaires", 0xc63b88, 0xffca70;
    Hurricane, "Œil du cyclone", 0x1554b2, 0x77fce8;
}

// Les coordonnées vont de zéro à un, de gauche à droite et de haut en bas.
// Les distances circulaires sont mesurées en unités de hauteur de la toile.
const AA: f32 = 0.008;
fn sat(x: f32) -> f32 {
    x.clamp(0., 1.)
}
fn sq(x: f32) -> f32 {
    x * x
}
fn dist(x: f32, y: f32) -> f32 {
    len(1.6 * x, y)
}
fn repeat(x: f32) -> f32 {
    x - x.floor()
}
fn cell(x: f32) -> f32 {
    repeat(x) - 0.5
}
fn edge(d: f32, w: f32) -> f32 {
    let u = sat(0.5 - 0.5 * d / w);
    sq(u) * (3. - 2. * u)
}
fn fill(d: f32) -> f32 {
    edge(d, AA)
}
fn line(d: f32, w: f32) -> f32 {
    fill(d.abs() - w)
}
fn glow(d: f32, w: f32) -> f32 {
    1. / (1. + sq(d / w))
}
fn hash(i: f32, j: f32) -> f32 {
    repeat((13.17 * i + 79.43 * j).sin() * 6151.7)
}
fn swell(x: f32) -> f32 {
    x.sin() + 0.48 * (2.6 * x + 1.).sin() + 0.2 * (5.3 * x).sin()
}

// Encres prémultipliées. Les tons qui dépassent la pleine intensité
// s'éclaircissent vers le blanc pour dessiner l'écume et les étoiles.
#[derive(Clone, Copy)]
struct Ink(f32, f32);
fn ink(hue: f32, light: f32) -> Ink {
    let b = sat(hue) * light;
    Ink(light - b, b)
}
impl Ink {
    fn over(self, top: Self, mask: f32) -> Self {
        let k = sat(mask);
        Self(self.0 + k * (top.0 - self.0), self.1 + k * (top.1 - self.1))
    }
    fn shore(self, x: f32, y: f32, t: f32, h: f32) -> Self {
        if y <= h - AA {
            self
        } else {
            self.over(water(x, y, t), fill(h - y))
        }
    }
    fn plus(self, other: Self) -> Self {
        Self(self.0 + other.0, self.1 + other.1)
    }
    fn rgb(self, a: Color, b: Color) -> Color {
        let peak = a.into_iter().chain(b).max().unwrap_or(0);
        let white = 0.61 * peak as f32 * (self.0 + self.1 - 1.).max(0.);
        std::array::from_fn(|i| (self.0 * a[i] as f32 + self.1 * b[i] as f32 + white + 0.5) as u8)
    }
}

fn sky(x: f32, y: f32, t: f32) -> Ink {
    let air = wave(6. * x - 1.1 * t + swell(5. * y + 0.3 * t));
    ink(1.3 * y - 0.2 + 0.27 * air, 0.29 + 0.62 * y + 0.2 * air)
}
fn water(x: f32, y: f32, t: f32) -> Ink {
    let r = wave(
        y * 117. + 2. * swell(14. * x - 2. * y + 0.65 * t) - 2.1 * t
            + 1.3 * swell(43. * y - 8. * x + t),
    );
    ink(
        0.15 + 0.52 * r,
        0.31 + 0.24 * r + 0.51 * sq(r) * wave(16. * x + t),
    )
}
fn stars(x: f32, y: f32, t: f32) -> Ink {
    let (u, v) = (x * 21., y * 13.);
    let k = hash(u.floor(), v.floor());
    let d = len(cell(u) + 0.66 * (k - 0.5), cell(v) + 0.33 * (34. * k).sin());
    let flicker = (0.29 + 0.71 * wave(1.4 * t + 43. * k)) * sq(wave(21. * k));
    let background = ink(0.16, 0.052 + 0.14 * wave(5. * x + 3. * y - 0.61 * t));
    background.plus(ink(
        k,
        glow(d, 0.044 + 0.08 * k) * flicker * edge(d - 0.172, 0.056),
    ))
}
impl Pattern {
    pub fn color(self, x: f32, y: f32, t: f32, a: Color, b: Color) -> Color {
        use Pattern::*;
        let c = match self {
            Lighthouse => land::lighthouse(x, y, t),
            Flats => land::flats(x, y, t),
            Lagoon => land::lagoon(x, y, t),
            Cliff => land::cliff(x, y, t),
            Breaker => land::breaker(x, y, t),
            Fjord => land::fjord(x, y, t),
            Falls => land::falls(x, y, t),
            River => land::river(x, y, t),
            Terrace => land::terrace(x, y, t),
            Canyon => land::canyon(x, y, t),
            Volcano => land::volcano(x, y, t),
            Salt => land::salt(x, y, t),
            Dunes => land::dunes(x, y, t),
            Pyramids => land::pyramids(x, y, t),
            Mesa => land::mesa(x, y, t),
            Karst => land::karst(x, y, t),
            Glacier => land::glacier(x, y, t),
            Geyser => land::geyser(x, y, t),
            Cave => land::cave(x, y, t),
            Floes => land::floes(x, y, t),
            Bridge => land::bridge(x, y, t),
            Viaduct => land::viaduct(x, y, t),
            Pagoda => land::pagoda(x, y, t),
            Cathedral => land::cathedral(x, y, t),
            Castle => land::castle(x, y, t),
            Theatre => land::theatre(x, y, t),
            Canal => land::canal(x, y, t),
            Rooftops => land::rooftops(x, y, t),
            Pier => land::pier(x, y, t),
            Harbor => land::harbor(x, y, t),
            MilkyWay => space::milky_way(x, y, t),
            Dipper => space::dipper(x, y, t),
            Meteors => space::meteors(x, y, t),
            Nebula => space::nebula(x, y, t),
            Galaxy => space::galaxy(x, y, t),
            Gravity => space::gravity(x, y, t),
            Binary => space::binary(x, y, t),
            Cluster => space::cluster(x, y, t),
            Pulsar => space::pulsar(x, y, t),
            Supernova => space::supernova(x, y, t),
            Asteroids => space::asteroids(x, y, t),
            Jovian => space::jovian(x, y, t),
            Craters => space::craters(x, y, t),
            Sun => space::sun(x, y, t),
            Earth => space::earth(x, y, t),
            Trails => space::trails(x, y, t),
            Cumulus => weather::cumulus(x, y, t),
            Cirrus => weather::cirrus(x, y, t),
            Mammatus => weather::mammatus(x, y, t),
            Rainbow => weather::rainbow(x, y, t),
            Tornado => weather::tornado(x, y, t),
            Thunder => weather::thunder(x, y, t),
            Snow => weather::snow(x, y, t),
            Inversion => weather::inversion(x, y, t),
            Dust => weather::dust(x, y, t),
            Hail => weather::hail(x, y, t),
            Virga => weather::virga(x, y, t),
            Sundogs => weather::sundogs(x, y, t),
            Lenticular => weather::lenticular(x, y, t),
            Hurricane => weather::hurricane(x, y, t),
        };
        c.rgb(a, b)
    }
}

#[cfg(test)]
mod tests;
