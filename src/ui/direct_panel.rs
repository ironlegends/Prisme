//! Bind SDK peripherals for this explicitly checked connection only.
use super::*;
use crate::lan::Mapping;
use openrgb::direct::Map::{self, Layout, Strip};

const MAPS: [Option<Map>; 8] = [
    None,
    Some(Strip(Mapping::Center, false)),
    Some(Strip(Mapping::Center, true)),
    Some(Strip(Mapping::Perimeter, false)),
    Some(Strip(Mapping::Perimeter, true)),
    Some(Strip(Mapping::Solid, false)),
    Some(Layout(false)),
    Some(Layout(true)),
];
fn labels(peer: &openrgb::direct::Peer) -> Vec<String> {
    let t = crate::i18n::tr;
    let mut items = vec![
        t("Désactivé").into_owned(),
        format!("{}  →", t("Centre")),
        format!("{}  ←", t("Centre")),
        format!("{}  ↻", t("Contour")),
        format!("{}  ↺", t("Contour")),
        t("Unie").into_owned(),
    ];
    if let Some(name) = peer.layout_name() {
        let name = t(name);
        items.extend([format!("{name}  →"), format!("{name}  ←")]);
    }
    if peer.studio.is_some() {
        items.push(format!("{} · Prisme", t("Disposition")));
    }
    items
}
fn maps(peer: &openrgb::direct::Peer) -> impl Iterator<Item = Option<Map>> {
    let n = if peer.layout_name().is_some() { 8 } else { 6 };
    MAPS.into_iter()
        .take(n)
        .chain(peer.studio.map(|_| Some(Map::Studio)))
}
pub(super) fn assign(d: &mut Desk, v: &View, index: usize, choice: usize) -> Result<(), String> {
    can_manage(v, true)?;
    let list = d.openrgb.current()?;
    let peer = list.direct.get(index).ok_or(VERIFY)?;
    let map = maps(peer).nth(choice).ok_or(VERIFY)?;
    if peer.mapping.is_none() && map.is_some() && list.direct_selected() >= openrgb::direct::LIMIT {
        return Err("Quatre appareils Direct maximum".into());
    }
    let Some((_, Ok(list))) = &mut d.openrgb.last else {
        return Err(VERIFY.into());
    };
    list.direct[index].mapping = map;
    if list.active_targets() == 0 {
        d.mode.sdk = false;
    }
    Ok(())
}
pub(super) fn choose(hwnd: HWND, d: &mut Desk, v: &View) -> Result<(), String> {
    can_manage(v, true)?;
    let list = d.openrgb.current()?;
    let epoch = crate::desktop::output_epoch();
    let items = list
        .direct
        .iter()
        .map(|p| {
            format!(
                "{}#{}  {}  ·  {} LED",
                if p.mapping.is_some() { "✓  " } else { "" },
                p.id,
                p.name,
                p.leds
            )
        })
        .collect::<Vec<_>>();
    reject_if(items.is_empty(), VERIFY)?;
    let Some(i) = native::menu(hwnd, 961, &items, None) else {
        return Ok(());
    };
    let current = maps(&list.direct[i]).position(|m| m == list.direct[i].mapping);
    let Some(choice) = native::menu(hwnd, 961, &labels(&list.direct[i]), current) else {
        return Ok(());
    };
    reject_if(epoch != crate::desktop::output_epoch(), VERIFY)?;
    assign(d, v, i, choice)
}
