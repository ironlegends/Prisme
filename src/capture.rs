//! Duplication du bureau Windows. Seul le dernier niveau réduit revient au CPU.
use windows::{
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_UNKNOWN,
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
    },
    core::Interface,
};

const TARGET: [usize; 2] = [160, 100];
mod convert;

pub struct Capture {
    duplication: IDXGIOutputDuplication,
    context: ID3D11DeviceContext,
    pyramid: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    staging: ID3D11Texture2D,
    dimensions: [u32; 2],
    bounds: [i32; 4],
    reduced: [u32; 2],
    format: DXGI_FORMAT,
    rotation: DXGI_MODE_ROTATION,
    target: [usize; 2],
    level: u32,
    initialized: bool,
}

fn mip_for([mut w, mut h]: [u32; 2], target: [usize; 2]) -> (u32, [u32; 2]) {
    let mut level = 0;
    while w / 2 >= target[0] as u32 && h / 2 >= target[1] as u32 {
        level += 1;
        w /= 2;
        h /= 2;
    }
    (level, [w, h])
}

fn error(e: windows::core::Error) -> String {
    format!("Capture de l’écran impossible ({e}).")
}

struct Attached {
    adapter: IDXGIAdapter1,
    output: IDXGIOutput1,
    bounds: [i32; 4],
}

fn attached_outputs() -> Result<Vec<Attached>, String> {
    // SAFETY: les interfaces possédées restent en vie durant l’énumération.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().map_err(error)?;
        let mut attached = Vec::new();
        for i in 0.. {
            let adapter = match factory.EnumAdapters1(i) {
                Ok(a) => a,
                Err(e) if e.code() == DXGI_ERROR_NOT_FOUND => break,
                Err(e) => return Err(error(e)),
            };
            for j in 0.. {
                let screen = match adapter.EnumOutputs(j) {
                    Ok(o) => o,
                    Err(e) if e.code() == DXGI_ERROR_NOT_FOUND => break,
                    Err(e) => return Err(error(e)),
                };
                let desc = screen.GetDesc().map_err(error)?;
                if desc.AttachedToDesktop.as_bool() {
                    let primary =
                        desc.DesktopCoordinates.left == 0 && desc.DesktopCoordinates.top == 0;
                    let r = desc.DesktopCoordinates;
                    let pair = Attached {
                        adapter: adapter.clone(),
                        output: screen.cast().map_err(error)?,
                        bounds: [r.left, r.top, r.right - r.left, r.bottom - r.top],
                    };
                    if primary {
                        attached.insert(0, pair);
                    } else {
                        attached.push(pair);
                    }
                }
            }
        }
        Ok(attached)
    }
}

// Respecter l’ordre des sorties DXGI, qui peut différer de la disposition du bureau.
pub fn display_bounds() -> Result<Vec<[i32; 4]>, String> {
    Ok(attached_outputs()?
        .into_iter()
        .map(|screen| screen.bounds)
        .collect())
}

impl Capture {
    pub fn new(display: u32) -> Result<Self, String> {
        Self::with_options(display, false, false)
    }

    pub fn with_options(display: u32, fine: bool, hdr: bool) -> Result<Self, String> {
        let Attached {
            adapter,
            output: screen,
            bounds,
        } = attached_outputs()?
            .into_iter()
            .nth(display as usize)
            .ok_or("Capture de l’écran impossible (DXGI output).")?;
        let (mut device, mut context) = (None, None);
        // SAFETY: ressources COM locales au même adaptateur, paramètres de
        // sortie initialisés par D3D11 et vérifiés avant utilisation.
        unsafe {
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .map_err(error)?;
            let device = device.ok_or("Capture de l’écran impossible (D3D11 device).")?;
            let context = context.ok_or("Capture de l’écran impossible (D3D11 context).")?;
            let advanced = hdr
                && screen
                    .cast::<IDXGIOutput6>()
                    .and_then(|screen| screen.GetDesc1())
                    .is_ok_and(|desc| {
                        matches!(
                            desc.ColorSpace,
                            DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020
                                | DXGI_COLOR_SPACE_RGB_STUDIO_G2084_NONE_P2020
                                | DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709
                        )
                    });
            let duplication = if advanced {
                screen
                    .cast::<IDXGIOutput5>()
                    .and_then(|screen| {
                        screen.DuplicateOutput1(
                            &device,
                            0,
                            &[DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_B8G8R8A8_UNORM],
                        )
                    })
                    .or_else(|_| screen.DuplicateOutput(&device))
            } else {
                screen.DuplicateOutput(&device)
            }
            .map_err(error)?;
            let desc = duplication.GetDesc();
            let rotation = desc.Rotation;
            if !matches!(
                rotation,
                DXGI_MODE_ROTATION_IDENTITY
                    | DXGI_MODE_ROTATION_UNSPECIFIED
                    | DXGI_MODE_ROTATION_ROTATE90
                    | DXGI_MODE_ROTATION_ROTATE180
                    | DXGI_MODE_ROTATION_ROTATE270
            ) {
                return Err("Capture de l’écran impossible (DXGI rotation).".into());
            }
            let mode = desc.ModeDesc;
            if !(mode.Format == DXGI_FORMAT_B8G8R8A8_UNORM
                || (advanced && mode.Format == DXGI_FORMAT_R16G16B16A16_FLOAT))
                || mode.Width == 0
                || mode.Height == 0
            {
                return Err("Capture de l’écran impossible (DXGI format).".into());
            }
            let dimensions = [mode.Width, mode.Height];
            let target = if fine { TARGET.map(|n| n * 2) } else { TARGET };
            let [w, h] = target;
            let (level, reduced) = mip_for(
                dimensions,
                if convert::swaps_axes(rotation) {
                    [h, w]
                } else {
                    target
                },
            );
            if level > 0
                && device.CheckFormatSupport(mode.Format).map_err(error)?
                    & D3D11_FORMAT_SUPPORT_MIP_AUTOGEN.0 as u32
                    == 0
            {
                return Err("Capture de l’écran impossible (D3D11 mipmaps).".into());
            }
            let texture = |desc: D3D11_TEXTURE2D_DESC| -> Result<ID3D11Texture2D, String> {
                let mut obj = None;
                device
                    .CreateTexture2D(&desc, None, Some(&mut obj))
                    .map_err(error)?;
                obj.ok_or_else(|| "Capture de l’écran impossible (D3D11 texture).".into())
            };
            let base = D3D11_TEXTURE2D_DESC {
                ArraySize: 1,
                Format: mode.Format,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                ..Default::default()
            };
            let pyramid = texture(D3D11_TEXTURE2D_DESC {
                Width: mode.Width,
                Height: mode.Height,
                MipLevels: level + 1,
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_SHADER_RESOURCE | D3D11_BIND_RENDER_TARGET).0 as u32,
                MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
                ..base
            })?;
            let mut view = None;
            device
                .CreateShaderResourceView(&pyramid, None, Some(&mut view))
                .map_err(error)?;
            let view = view.ok_or("Capture de l’écran impossible (D3D11 view).")?;
            let staging = texture(D3D11_TEXTURE2D_DESC {
                Width: reduced[0],
                Height: reduced[1],
                MipLevels: 1,
                Usage: D3D11_USAGE_STAGING,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                ..base
            })?;
            Ok(Self {
                duplication,
                context,
                pyramid,
                view,
                staging,
                dimensions,
                bounds,
                reduced,
                rotation,
                target,
                format: mode.Format,
                level,
                initialized: false,
            })
        }
    }

    pub fn dimensions(&self) -> [u32; 2] {
        let [w, h] = self.dimensions;
        if convert::swaps_axes(self.rotation) {
            [h, w]
        } else {
            [w, h]
        }
    }

    pub fn bounds(&self) -> [i32; 4] {
        self.bounds
    }

    pub fn hdr(&self) -> bool {
        self.format == DXGI_FORMAT_R16G16B16A16_FLOAT
    }

    pub fn read(&mut self, out: &mut [[u8; 3]], timeout: u32) -> Result<bool, String> {
        if out.len() != self.target[0] * self.target[1] {
            return Err("Capture de l’écran impossible (canvas size).".into());
        }
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource = None;
        // SAFETY: chaque acquisition réussie est libérée, y compris en cas
        // d’échec de conversion COM. La copie précède la libération.
        unsafe {
            if let Err(e) = self
                .duplication
                .AcquireNextFrame(timeout, &mut info, &mut resource)
            {
                if e.code() == DXGI_ERROR_WAIT_TIMEOUT {
                    return Ok(false);
                }
                return Err(error(e));
            }
            let updated = !self.initialized || info.LastPresentTime != 0;
            let copied = if updated {
                resource
                    .ok_or_else(|| "Capture de l’écran impossible (DXGI frame).".to_owned())
                    .and_then(|r| {
                        let frame: ID3D11Texture2D = r.cast().map_err(error)?;
                        let mut desc = D3D11_TEXTURE2D_DESC::default();
                        frame.GetDesc(&mut desc);
                        if [desc.Width, desc.Height] != self.dimensions
                            || desc.Format != self.format
                        {
                            return Err("La configuration de l’écran a changé.".into());
                        }
                        self.context.CopySubresourceRegion(
                            &self.pyramid,
                            0,
                            0,
                            0,
                            0,
                            &frame,
                            0,
                            None,
                        );
                        Ok(())
                    })
            } else {
                Ok(())
            };
            self.duplication.ReleaseFrame().map_err(error)?;
            copied?;
            if !updated {
                return Ok(false);
            }
        }
        self.readback(out)?;
        self.initialized = true;
        Ok(true)
    }

    fn readback(&self, out: &mut [[u8; 3]]) -> Result<(), String> {
        if out.len() != self.target[0] * self.target[1] {
            return Err("Capture de l’écran impossible (canvas size).".into());
        }
        // SAFETY: les dimensions du niveau et de la texture de lecture sont
        // identiques. Les lectures CPU sont bornées par Map et Unmap.
        unsafe {
            if self.level > 0 {
                self.context.GenerateMips(&self.view);
            }
            self.context.CopySubresourceRegion(
                &self.staging,
                0,
                0,
                0,
                0,
                &self.pyramid,
                self.level,
                None,
            );
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut map))
                .map_err(error)?;
            let valid = !map.pData.is_null()
                && map.RowPitch >= self.reduced[0] * if self.hdr() { 8 } else { 4 };
            if valid {
                convert::convert_frame(
                    map.pData.cast(),
                    map.RowPitch as usize,
                    self.reduced.map(|v| v as usize),
                    out,
                    self.target,
                    self.rotation,
                    self.hdr(),
                );
            }
            self.context.Unmap(&self.staging, 0);
            if !valid {
                return Err("Capture de l’écran impossible (D3D11 readback).".into());
            }
        }
        Ok(())
    }
}

/// Deux textures complètes conservées sur le GPU. Aucun pixel du bureau et
/// aucune sortie matérielle. Le chemin copie, réduction et lecture reste réel.
pub struct Pattern {
    capture: Capture,
    images: [ID3D11Texture2D; 2],
}
impl Pattern {
    pub fn new(display: u32) -> Result<Self, String> {
        let capture = Capture::new(display)?;
        if !matches!(
            capture.rotation,
            DXGI_MODE_ROTATION_IDENTITY | DXGI_MODE_ROTATION_UNSPECIFIED
        ) {
            return Err("Capture de l’écran impossible (synthetic rotation).".into());
        }
        let [w, h] = capture.dimensions;
        let n = (w as usize)
            .checked_mul(h as usize)
            .filter(|&n| n <= 40_000_000)
            .ok_or("Capture de l’écran impossible (synthetic size).")?;
        // SAFETY: chaque texture BGRA est initialisée avec w × h pixels valides.
        unsafe {
            let device = capture.context.GetDevice().map_err(error)?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            capture.pyramid.GetDesc(&mut desc);
            desc.MipLevels = 1;
            desc.BindFlags = 0;
            desc.MiscFlags = 0;
            let make = |flip: bool| -> Result<ID3D11Texture2D, String> {
                let mut data = vec![[0u8; 4]; n];
                for (i, p) in data.iter_mut().enumerate() {
                    let left = (i % w as usize) < (w as usize / 2);
                    let top = (i / w as usize) < (h as usize / 2);
                    *p = [
                        if flip { 61 } else { 16 },
                        if top ^ flip { 190 } else { 25 },
                        if left ^ flip { 220 } else { 33 },
                        255,
                    ];
                }
                let initial = D3D11_SUBRESOURCE_DATA {
                    pSysMem: data.as_ptr().cast(),
                    SysMemPitch: w * 4,
                    SysMemSlicePitch: 0,
                };
                let mut tex = None;
                device
                    .CreateTexture2D(&desc, Some(&initial), Some(&mut tex))
                    .map_err(error)?;
                tex.ok_or("Capture de l’écran impossible (synthetic texture).".into())
            };
            let images = [make(false)?, make(true)?];
            Ok(Self { capture, images })
        }
    }
    pub fn dimensions(&self) -> [u32; 2] {
        self.capture.dimensions
    }
    pub fn frame(&self, i: u64, out: &mut [[u8; 3]]) -> Result<(), String> {
        let slot = (i % 2) as usize;
        // SAFETY: deux textures du même périphérique, dimensions et format identiques.
        unsafe {
            self.capture.context.CopySubresourceRegion(
                &self.capture.pyramid,
                0,
                0,
                0,
                0,
                &self.images[slot],
                0,
                None,
            );
        }
        self.capture.readback(out)?;
        let corners = if slot == 0 {
            [[220, 190, 16], [33, 25, 16]]
        } else {
            [[33, 25, 61], [220, 190, 61]]
        };
        if out[0] != corners[0] || out[out.len() - 1] != corners[1] {
            return Err("Capture de l’écran impossible (synthetic mismatch).".into());
        }
        Ok(())
    }
}

fn axis(n: usize, extent: usize, target: usize) -> (usize, usize, f32) {
    let p = ((n as f32 + 0.5) * extent as f32 / target as f32 - 0.5).clamp(0., (extent - 1) as f32);
    let i = p as usize;
    (i, (i + 1).min(extent - 1), p - i as f32)
}

// SAFETY: src doit exposer h lignes de w pixels BGRA, espacées de pitch octets.
// Le remplissage en fin de ligne peut être non initialisé.
unsafe fn resize(
    src: *const u8,
    pitch: usize,
    [w, h]: [usize; 2],
    out: &mut [[u8; 3]],
    [ow, oh]: [usize; 2],
) {
    let row = |y: usize| unsafe { std::slice::from_raw_parts(src.add(y * pitch), w * 4) };
    let columns: Vec<_> = (0..ow).map(|x| axis(x, w, ow)).collect();
    for (y, dst) in out.chunks_exact_mut(ow).enumerate() {
        let (y0, y1, ty) = axis(y, h, oh);
        let (a, b) = (row(y0), row(y1));
        for (pixel, &(x0, x1, tx)) in dst.iter_mut().zip(&columns) {
            for (c, channel) in pixel.iter_mut().enumerate() {
                let (l, r) = (x0 * 4 + 2 - c, x1 * 4 + 2 - c);
                let top = a[l] as f32 * (1. - tx) + a[r] as f32 * tx;
                let bottom = b[l] as f32 * (1. - tx) + b[r] as f32 * tx;
                *channel = (top * (1. - ty) + bottom * ty + 0.5) as u8;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn precision_uses_a_different_gpu_level_before_readback() {
        assert_eq!(mip_for([1920, 1080], [320, 200]), (2, [480, 270]));
        assert_eq!(mip_for([3840, 2160], [200, 320]), (2, [960, 540]));
    }

    #[test]
    fn mip_preserves_minimum_dimensions() {
        assert_eq!(mip_for([1920, 1080], TARGET), (3, [240, 135]));
        assert_eq!(mip_for([3840, 2160], TARGET), (4, [240, 135]));
        assert_eq!(mip_for([319, 200], TARGET), (0, [319, 200]));
    }

    #[test]
    #[ignore = "requires an active DXGI output"]
    fn gpu_roundtrip() -> Result<(), String> {
        let cap = Capture::new(0)?;
        let [w, h] = cap.dimensions;
        let bounds = display_bounds()?;
        assert_eq!(bounds[0][2..], cap.dimensions().map(|d| d as i32));
        let input = vec![[11u8, 27, 85, 255]; (w * h) as usize];
        // SAFETY: données BGRA synthétiques couvrant toute la texture de niveau 0.
        unsafe {
            cap.context
                .UpdateSubresource(&cap.pyramid, 0, None, input.as_ptr().cast(), w * 4, 0);
        }
        let mut out = vec![[0; 3]; 16000];
        cap.readback(&mut out)?;
        assert!(out.iter().all(|rgb| *rgb == [85, 27, 11]));
        Ok(())
    }

    #[test]
    #[ignore = "run tools/verify_render.py with the NASA video offscreen"]
    fn reference_frames_offscreen() -> Result<(), String> {
        use crate::engine::{PIXELS, Picture};
        use std::io::Read;
        let root = std::path::PathBuf::from(
            std::env::var_os("PRISME_RENDU_TEST").ok_or("Use tools/verify_render.py.")?,
        );
        let reference: serde_json::Value =
            serde_json::from_str(include_str!("../proof/video-04/canevas-04.json")).unwrap();
        let expected = reference["frames"].as_object().unwrap();
        assert_eq!(expected.len(), 20);
        let cap = Capture::new(0)?;
        let [w, h] = cap.dimensions();
        assert_eq!(cap.dimensions, [w, h]);
        assert_eq!([w, h], [1920, 1080]);
        let mut input = vec![0u8; (w * h * 4) as usize];
        let mut pixels = vec![[0; 3]; PIXELS];
        let mut differences = vec![];
        for (label, hash) in expected {
            let mut f = std::fs::File::open(root.join(format!("{label}.bgra")))
                .map_err(|_| "Missing test frame")?;
            f.read_exact(&mut input)
                .map_err(|_| "Incomplete test frame")?;
            // SAFETY: la texture de niveau zéro a exactement la taille du tampon BGRA.
            // On ne demande aucune image au bureau et on n'ouvre aucune sortie RGB.
            unsafe {
                cap.context.UpdateSubresource(
                    &cap.pyramid,
                    0,
                    None,
                    input.as_ptr().cast(),
                    w * 4,
                    0,
                );
            }
            cap.readback(&mut pixels)?;
            let mut picture = Picture::new(50, 4);
            picture.update(&pixels);
            if crate::openrgb_portable::verify(
                picture.pixels().as_flattened(),
                hash.as_str().unwrap(),
            )
            .is_err()
            {
                differences.push(label);
            }
        }
        assert!(differences.is_empty(), "Render mismatches {differences:?}");
        eprintln!("PRISME_IMAGES_OK {}", expected.len());
        Ok(())
    }

    #[test]
    fn bilinear_rgb_ignores_alpha_and_padding() {
        let data = [
            0, 0, 200, 255, 0, 200, 0, 0, 9, 9, 9, 9, 200, 0, 0, 0, 0, 0, 0, 255, 9, 9, 9, 9,
        ];
        let mut out = [[0; 3]; 1];
        // SAFETY: deux lignes de deux pixels séparées par quatre octets.
        unsafe {
            resize(data.as_ptr(), 12, [2, 2], &mut out, [1, 1]);
        }
        assert_eq!(out, [[50, 50, 50]]);
        let mut corners = [[0; 3]; 4];
        unsafe {
            resize(data.as_ptr(), 12, [2, 2], &mut corners, [2, 2]);
        }
        assert_eq!(corners, [[200, 0, 0], [0, 200, 0], [0, 0, 200], [0, 0, 0]]);
    }
}
