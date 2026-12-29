//! Relevés en ligne de commande : inventaire, image d’essai et mesure. Aucune commande Govee sans association.
use super::*;

pub fn diagnostic() -> Result<serde_json::Value, String> {
    let endpoints = hardware::inventory()?;
    let profile = profile::load(&endpoints)?;
    let owners = hardware::owners()?;
    let sdk = match Server::connect() {
        Ok(s) => serde_json::json!(s.devices()),
        Err(e) => e.into(),
    };
    // Sans association de session, un ancien profil ne désigne aucune cible réseau.
    let lamp = serde_json::json!({"paired":false, "areas":Config::load().ok().map(|c|c.areas)});
    Ok(
        serde_json::json!({"profile":profile,"owners":owners,"usb":available(&endpoints,&profile),
        "led_samples":Layout::new(&profile).count(),"govee":lamp,"sdk":sdk,"evga":evga::present(),"vengeance":vengeance::present(),
        "desktop":desktop::unlocked(),"display_on":desktop::powered(),"emission":false}),
    )
}

pub fn encoded_count(frame: &Frame) -> usize {
    hardware::MODELS
        .iter()
        .map(|(d, _)| {
            let values: Vec<_> = hardware::keys(*d)
                .iter()
                .filter_map(|k| frame.get(*k).cloned())
                .collect();
            usb::frame(*d, &values).map_or(0, |v| v.len())
        })
        .sum()
}

/// Fixed input and layout. Do not call Runtime::new, tick or deliver on this path.
#[cfg(any(test, feature = "studio-lab"))]
pub fn fixture() -> Result<serde_json::Value, String> {
    let mut p = profile::standalone(&[]);
    for &key in hardware::MODELS
        .into_iter()
        .flat_map(|(d, _)| hardware::keys(d))
    {
        let [w, h] = crate::studio::size(key);
        p.zones.insert(
            key.into(),
            profile::Zone {
                x: 40.,
                y: 40.,
                sx: 240. / f32::from(w),
                sy: 120. / f32::from(h),
                degrees: 0.,
                enabled: true,
                count: if w == 40 { 40 } else { 0 },
            },
        );
    }
    let mut rt = Runtime::from_devices(p, Err(crate::backup::MISSING.into()), &[], vec![]);
    let mut look = rt.look.clone();
    look.scene = Scene::Gradient;
    rt.apply(look, false, rt.output_epoch)?;
    rt.read_source()?;
    rt.compose();
    let frame = rt.routed_frame();
    Ok(serde_json::json!({
        "samples": rt.view.leds, "usb_reports_encoded": encoded_count(&frame), "argb1": frame.get("argb1")
    }))
}

pub fn measure(seconds: u64, synthetic: bool) -> Result<serde_json::Value, String> {
    let mut rt = Runtime::new()?;
    let interval = Duration::from_secs_f64(1. / rt.view.rate as f64);
    let mut iterations = 0u64;
    let mut commands = 0;
    let mut processing = Duration::ZERO;
    let mut durations = vec![];
    let mut frames_changed = 0;
    let pattern = synthetic.then(|| Pattern::new(rt.p.display)).transpose()?;
    if let Some(p) = &pattern {
        rt.view.screen = p.dimensions();
    }
    let start = Instant::now();
    let mut next = start;
    let mut nonuniform = false;
    while start.elapsed().as_secs() < seconds {
        let begin = Instant::now();
        if let Some(p) = &pattern {
            p.frame(iterations, &mut rt.screen.pixels)?;
            rt.pic.update(&rt.screen.pixels);
            let frame = rt.view.layout.frame(&rt.pic, rt.cfg.as_ref(), 100);
            frames_changed += u64::from(rt.view.samples != frame);
            rt.view.samples = frame;
        } else {
            // Le banc de mesure ne possède aucune sortie et distingue l’état
            // de l'écran du contenu éventuellement ancien fourni par GDI.
            rt.sample()?;
        }
        if !nonuniform {
            nonuniform = rt.screen.pixels.iter().any(|c| *c != rt.screen.pixels[0]);
        }
        commands += encoded_count(&rt.view.samples);
        let elapsed = begin.elapsed();
        processing += elapsed;
        durations.push(elapsed);
        iterations += 1;
        next += interval;
        thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    durations.sort_unstable();
    let p95 = durations[durations.len() * 95 / 100];
    Ok(
        serde_json::json!({"seconds":start.elapsed().as_secs_f32(),"cycles":iterations,"average_ms":processing.as_secs_f64()*1000./iterations as f64,
        "p95_ms":p95.as_secs_f64()*1000.,"over_budget":durations.iter().filter(|&&d|d>interval).count(),"pattern_changes":frames_changed,
        "synthetic":synthetic,"nonuniform":nonuniform,"profiles":rt.view.zones,"samples":rt.view.leds,
        "govee_segments":rt.view.samples.get("govee").map_or(0,Vec::len),"usb_reports_encoded":commands,"physical_updates":rt.view.packets,
        "source":if synthetic {"Mire D3D11"} else {&rt.view.capture},"dxgi_frames":rt.view.dxgi_frames,
        "gdi_frames":rt.view.updates - rt.view.dxgi_frames,"display_on":desktop::powered(),"resolution":rt.view.screen}),
    )
}
