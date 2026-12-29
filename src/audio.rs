//! Sortie audio Windows en mode partagé. Aucun enregistrement, aucune entrée micro.
use std::time::{Duration, Instant};
use windows::{
    Win32::{
        Media::{
            Audio::*,
            KernelStreaming::{KSDATAFORMAT_SUBTYPE_PCM, WAVE_FORMAT_EXTENSIBLE},
            Multimedia::{KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, WAVE_FORMAT_IEEE_FLOAT},
        },
        System::Com::*,
    },
    core::GUID,
};

const SILENT: u32 = AUDCLNT_BUFFERFLAGS_SILENT.0 as u32;
const GAP: u32 = AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32;

mod response;
pub use response::{Channel, Envelope, Response};

struct Format {
    rate: u32,
    channels: usize,
    width: usize,
    float: bool,
}

impl Format {
    fn parse(w: WAVEFORMATEX, subtype: Option<GUID>) -> Result<Self, String> {
        let float = match (u32::from(w.wFormatTag), subtype) {
            (WAVE_FORMAT_PCM, _) | (WAVE_FORMAT_EXTENSIBLE, Some(KSDATAFORMAT_SUBTYPE_PCM)) => {
                false
            }
            (WAVE_FORMAT_IEEE_FLOAT, _)
            | (WAVE_FORMAT_EXTENSIBLE, Some(KSDATAFORMAT_SUBTYPE_IEEE_FLOAT)) => true,
            _ => return Err("Format de sortie audio non pris en charge".into()),
        };
        let rate = w.nSamplesPerSec;
        let bits = w.wBitsPerSample;
        let channels = usize::from(w.nChannels);
        let width = usize::from(bits / 8);
        if !(1..=32).contains(&channels)
            || !(8000..=384000).contains(&rate)
            || channels * width != usize::from(w.nBlockAlign)
            || !matches!((float, bits), (true, 32 | 64) | (false, 8 | 16 | 24 | 32))
        {
            return Err("Format de sortie audio non pris en charge".into());
        }
        Ok(Self {
            rate,
            channels,
            width,
            float,
        })
    }

    fn stride(&self) -> usize {
        self.channels * self.width
    }

    // Les bits utiles des entiers extensibles sont alignés à gauche dans le conteneur.
    fn decode(&self, bytes: &[u8]) -> f64 {
        let value = match (self.float, bytes) {
            (false, &[a]) => (f64::from(a) - 128.) / 128.,
            (false, &[a, b]) => f64::from(i16::from_le_bytes([a, b])) / 32768.,
            (false, &[a, b, c]) => f64::from(i32::from_le_bytes([0, a, b, c])) / 2147483648.,
            (false, &[a, b, c, d]) => f64::from(i32::from_le_bytes([a, b, c, d])) / 2147483648.,
            (true, &[a, b, c, d]) => f64::from(f32::from_le_bytes([a, b, c, d])),
            (true, &[a, b, c, d, e, f, g, h]) => f64::from_le_bytes([a, b, c, d, e, f, g, h]),
            _ => return 0.,
        };
        if value.is_finite() {
            value.clamp(-1., 1.)
        } else {
            0.
        }
    }
}

struct Analyzer {
    format: Format,
    channel: Channel,
    coeff: [[f64; 3]; 16],
    delays: Vec<[[f64; 2]; 16]>,
    energy: [f64; 16],
    smoothing: f64,
    zero_frames: u32,
}

impl Analyzer {
    fn new(format: Format) -> Self {
        let rate = f64::from(format.rate);
        // Seize filtres passe-bande biquadratiques, Q = 3. On reste sous Nyquist.
        let top = (rate * 0.45).min(16000.);
        let coeff = std::array::from_fn(|i| {
            let hz = 40. * (top / 40.).powf(i as f64 / 15.);
            let (sin, cos) = (std::f64::consts::TAU * hz / rate).sin_cos();
            let alpha = sin / 6.;
            let scale = 1. / (1. + alpha);
            [alpha * scale, 2. * cos * scale, (alpha - 1.) * scale]
        });
        Self {
            zero_frames: 0,
            channel: Channel::Mix,
            delays: vec![[[0.; 2]; 16]; format.channels],
            format,
            coeff,
            energy: [0.; 16],
            smoothing: 1. - (-1. / (0.025 * rate)).exp(),
        }
    }

    fn select(&mut self, channel: Channel) {
        // Seules les sorties à deux canaux désignent un couple gauche/droite.
        let selected = if self.format.channels == 2 {
            channel
        } else {
            Channel::Mix
        };
        if self.channel != selected {
            self.reset();
            self.channel = selected;
        }
    }

    fn reset(&mut self) {
        self.delays.fill([[0.; 2]; 16]);
        self.energy.fill(0.);
        self.zero_frames = 0;
    }

    fn packet(&mut self, bytes: &[u8], flags: u32) -> Result<(), String> {
        if flags & (GAP | SILENT) != 0 {
            self.reset();
        }
        if flags & SILENT != 0 {
            return Ok(());
        }
        if !bytes.len().is_multiple_of(self.format.stride()) {
            return Err("Son du PC indisponible (packet).".into());
        }
        let (first, count) = match self.channel {
            Channel::Mix => (0, self.format.channels),
            Channel::Left => (0, 1),
            Channel::Right => (1, 1),
        };
        for frame in bytes.chunks_exact(self.format.stride()) {
            let mut silent = true;
            let mut power = [0.; 16];
            for (state, bytes) in self
                .delays
                .iter_mut()
                .zip(frame.chunks_exact(self.format.width))
                .skip(first)
                .take(count)
            {
                let input = self.format.decode(bytes);
                silent &= input == 0.;
                for i in 0..16 {
                    let [b, a1, a2] = self.coeff[i];
                    let y = b * input + state[i][0];
                    state[i] = [a1 * y + state[i][1], a2 * y - b * input];
                    power[i] += y * y;
                }
            }
            // Certains pilotes transmettent des zéros sans drapeau SILENT.
            self.zero_frames = if silent { self.zero_frames + 1 } else { 0 };
            if self.zero_frames >= self.format.rate * 90 / 1000 {
                self.reset();
                continue;
            }
            for (energy, sum) in self.energy.iter_mut().zip(power) {
                *energy += self.smoothing * (sum / count as f64 - *energy);
            }
        }
        Ok(())
    }

    fn idle(&mut self, elapsed: Duration) {
        if elapsed >= Duration::from_millis(90) {
            self.reset();
        }
    }

    fn levels(&self) -> [f32; 16] {
        self.energy.map(|e| (2. * e).sqrt().min(1.) as f32)
    }
}

// La dernière référence COM doit disparaître avant CoUninitialize sur le même thread.
struct Apartment(std::marker::PhantomData<std::rc::Rc<()>>);
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

struct ComMemory<T>(*mut T);
impl<T> Drop for ComMemory<T> {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0.cast())) }
    }
}

fn error(e: windows::core::Error) -> String {
    format!("Son du PC indisponible ({e}).")
}

fn endpoint(devices: &IMMDeviceEnumerator) -> Result<(IMMDevice, Vec<u16>), String> {
    unsafe {
        let device = devices
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .map_err(error)?;
        let id = device.GetId().map_err(error)?;
        let _allocation = ComMemory(id.0);
        if id.is_null() {
            return Err("Son du PC indisponible (endpoint).".into());
        }
        Ok((device, id.as_wide().to_vec()))
    }
}

pub struct Loopback {
    capture: IAudioCaptureClient,
    client: IAudioClient,
    devices: IMMDeviceEnumerator,
    device_id: Vec<u16>,
    check_time: Instant,
    last_packet: Instant,
    last_update: Instant,
    envelope: Envelope,
    analyzer: Analyzer,
    _apartment: Apartment,
}

impl Loopback {
    pub fn open() -> Result<Self, String> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED)
                .ok()
                .map_err(error)?;
            let apartment = Apartment(std::marker::PhantomData);
            let devices = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(error)?;
            let (device, device_id) = endpoint(&devices)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None).map_err(error)?;
            let mix = ComMemory(client.GetMixFormat().map_err(error)?);
            if mix.0.is_null() {
                return Err("Format de sortie audio non pris en charge".into());
            }
            let w = *mix.0;
            let subtype = if u32::from(w.wFormatTag) == WAVE_FORMAT_EXTENSIBLE {
                if usize::from(w.cbSize)
                    < size_of::<WAVEFORMATEXTENSIBLE>() - size_of::<WAVEFORMATEX>()
                {
                    return Err("Format de sortie audio non pris en charge".into());
                }
                Some((*mix.0.cast::<WAVEFORMATEXTENSIBLE>()).SubFormat)
            } else {
                None
            };
            let analyzer = Analyzer::new(Format::parse(w, subtype)?);
            // Tampon partagé de 100 ms, interrogé sans attendre un événement.
            client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_LOOPBACK,
                    1_000_000,
                    0,
                    mix.0,
                    None,
                )
                .map_err(error)?;
            let capture = client.GetService().map_err(error)?;
            client.Start().map_err(error)?;
            let now = Instant::now();
            Ok(Self {
                capture,
                client,
                devices,
                device_id,
                check_time: now,
                last_packet: now,
                last_update: now,
                envelope: Default::default(),
                analyzer,
                _apartment: apartment,
            })
        }
    }

    /// Une erreur demande au moteur de fermer la session puis de rouvrir la sortie.
    pub fn sample(&mut self, response: Response) -> Result<[f32; 16], String> {
        if self.check_time.elapsed() >= Duration::from_secs(1) {
            if endpoint(&self.devices)?.1 != self.device_id {
                return Err("La sortie audio par défaut a changé".into());
            }
            self.check_time = Instant::now();
        }
        let previous = self.analyzer.channel;
        self.analyzer.select(response.channel);
        if self.analyzer.channel != previous {
            self.envelope = Envelope::default();
        }
        self.analyzer.idle(self.last_packet.elapsed());
        // Borner le travail même si le périphérique produit encore des paquets.
        for _ in 0..32 {
            let mut data = std::ptr::null_mut();
            let mut frames = 0;
            let mut flags = 0;
            unsafe {
                if self.capture.GetNextPacketSize().map_err(error)? == 0 {
                    break;
                }
                self.capture
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None)
                    .map_err(error)?;
                if frames == 0 {
                    break;
                } // AUDCLNT_S_BUFFER_EMPTY
                // Le pointeur fourni par WASAPI vaut uniquement jusqu’à ReleaseBuffer.
                // Un paquet marqué silencieux peut avoir un pointeur nul.
                let result = if flags & SILENT != 0 {
                    self.analyzer.packet(&[], flags)
                } else if data.is_null() {
                    Err("Son du PC indisponible (buffer).".into())
                } else {
                    let len = frames as usize * self.analyzer.format.stride();
                    self.analyzer
                        .packet(std::slice::from_raw_parts(data, len), flags)
                };
                self.capture.ReleaseBuffer(frames).map_err(error)?;
                result?;
                if flags & GAP != 0 {
                    self.envelope = Envelope::default();
                }
            }
            self.last_packet = Instant::now();
        }
        let now = Instant::now();
        let dt = now
            .saturating_duration_since(self.last_update)
            .as_secs_f32();
        self.last_update = now;
        Ok(self.envelope.process(response, self.analyzer.levels(), dt))
    }
}

impl Drop for Loopback {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn wave(tag: u16, bits: u16) -> WAVEFORMATEX {
        WAVEFORMATEX {
            wFormatTag: tag,
            nSamplesPerSec: 48000,
            nChannels: 2,
            wBitsPerSample: bits,
            nBlockAlign: bits / 4,
            ..Default::default()
        }
    }

    fn stereo() -> Analyzer {
        Analyzer::new(Format::parse(wave(3, 32), None).unwrap())
    }

    #[test]
    fn audio_response_settings_round_trip_without_enabling_capture() {
        use crate::studio::Look;
        let old: Look = serde_json::from_str("{}").unwrap();
        assert!(
            serde_json::to_value(&old)
                .unwrap()
                .get("audio_response")
                .is_none()
        );
        let response =
            serde_json::json!({"gate":6,"channel":"left","attack_ms":30,"release_ms":250});
        let config = serde_json::json!({"audio_response":response});
        let look: Look = serde_json::from_value(config.clone()).unwrap();
        assert!(look.valid());
        assert_eq!(old.scene, look.scene);
        assert_eq!(
            serde_json::to_value(&look).unwrap()["audio_response"],
            response
        );
        for (key, n) in [("gate", 51), ("attack_ms", 501), ("release_ms", 2001)] {
            let mut bad = config.clone();
            bad["audio_response"][key] = n.into();
            assert!(!serde_json::from_value::<Look>(bad).unwrap().valid());
        }
        for field in [
            serde_json::json!({"channel":"input"}),
            serde_json::json!({"microphone":true}),
        ] {
            assert!(
                serde_json::from_value::<Look>(serde_json::json!({"audio_response":field}))
                    .is_err()
            );
        }
    }

    fn tone(hz: f32) -> Vec<u8> {
        (0..9600)
            .flat_map(|i| {
                let s = 0.6 * (TAU * hz * i as f32 / 48000.).sin();
                [s, -s].into_iter().flat_map(f32::to_le_bytes)
            })
            .collect()
    }

    #[test]
    fn audio_stereo_selection_isolates_each_channel_and_forgets_the_previous_side() {
        let mut analyzer = stereo();
        let left = tone(55.);
        let right = tone(12000.);
        let input: Vec<u8> = left
            .as_chunks::<8>()
            .0
            .iter()
            .zip(right.as_chunks::<8>().0)
            .flat_map(|(a, b)| a[..4].iter().chain(&b[4..]).copied())
            .collect();
        for (channel, bass, treble) in [
            (Channel::Left, true, false),
            (Channel::Right, false, true),
            (Channel::Mix, true, true),
        ] {
            analyzer.select(channel);
            assert_eq!(analyzer.levels(), [0.; 16]);
            analyzer.packet(&input, 0).unwrap();
            let levels = analyzer.levels();
            assert_eq!(levels[..5].iter().any(|&v| v > 0.1), bass);
            assert_eq!(levels[11..].iter().any(|&v| v > 0.1), treble);
        }
        let mut mono = Analyzer::new(
            Format::parse(
                WAVEFORMATEX {
                    nChannels: 1,
                    nBlockAlign: 4,
                    ..wave(3, 32)
                },
                None,
            )
            .unwrap(),
        );
        mono.select(Channel::Right);
        assert_eq!(mono.channel, Channel::Mix);
    }

    #[test]
    fn bass_mids_and_treble_survive_inverted_stereo_and_packet_splits() {
        for (hz, expected) in [(55., 0..3), (1000., 7..10), (12000., 13..16)] {
            let mut whole = stereo();
            let mut split = stereo();
            let input = tone(hz);
            whole.packet(&input, 0).unwrap();
            for packet in input.chunks(8 * 217) {
                split.packet(packet, 0).unwrap();
            }
            let levels = split.levels();
            assert_eq!(levels, whole.levels());
            assert!(levels.iter().all(|x| (0.0..=1.0).contains(x)));
            let (peak, level) = levels
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .unwrap();
            assert!(
                expected.contains(&peak) && *level > 0.3,
                "{hz} Hz {levels:?}"
            );
        }
    }

    #[test]
    fn reset_on_silent_packet_or_gap() {
        let mut a = stereo();
        assert_eq!(a.levels(), [0.; 16]);
        for flag in [
            AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY,
            AUDCLNT_BUFFERFLAGS_SILENT,
        ] {
            a.packet(&tone(400.), 0).unwrap();
            assert!(a.levels().iter().any(|x| *x > 0.1));
            a.packet(&[], flag.0 as u32).unwrap();
            assert_eq!(a.levels(), [0.; 16]);
        }
    }

    #[test]
    fn inactivity_expires_and_does_not_leak_into_the_next_packet() {
        let mut a = stereo();
        a.packet(&tone(1000.), 0).unwrap();
        a.idle(Duration::from_millis(4));
        assert!(a.levels().iter().any(|x| *x > 0.3));
        a.idle(Duration::from_millis(100));
        a.packet(&[0; 8], 0).unwrap();
        assert_eq!(a.levels(), [0.; 16]);
    }

    #[test]
    fn unflagged_digital_silence_also_settles_to_zero() {
        let mut a = stereo();
        a.packet(&tone(450.), 0).unwrap();
        for _ in 0..30 {
            a.packet(&[0; 8 * 480], 0).unwrap();
        }
        assert_eq!(a.levels(), [0.; 16]);
    }

    #[test]
    fn extensible_subtypes() {
        let w = wave(65534, 32);
        let float = Format::parse(w, Some(KSDATAFORMAT_SUBTYPE_IEEE_FLOAT)).unwrap();
        assert_eq!(float.decode(&(-0.625f32).to_le_bytes()), -0.625);
        let pcm = Format::parse(w, Some(KSDATAFORMAT_SUBTYPE_PCM)).unwrap();
        assert_eq!(pcm.decode(&0x40000000i32.to_le_bytes()), 0.5);
        assert!(Format::parse(w, Some(GUID::zeroed())).is_err());
        let double = Format::parse(wave(3, 64), None).unwrap();
        assert_eq!(double.decode(&0.25f64.to_le_bytes()), 0.25);
    }

    #[test]
    fn formats_and_invalid_input() {
        for bits in [8, 16, 24, 32] {
            let f = Format::parse(wave(1, bits), None).unwrap();
            let mut bytes = vec![0; (bits / 8) as usize];
            if bits != 8 {
                *bytes.last_mut().unwrap() = 128;
            }
            assert_eq!(f.decode(&bytes), -1.);
        }
        let float = Format::parse(wave(3, 32), None).unwrap();
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(float.decode(&value.to_le_bytes()), 0.);
        }
        assert_eq!(float.decode(&5f32.to_le_bytes()), 1.);
        for bad in [
            wave(3, 16),
            wave(1, 20),
            wave(65534, 32),
            wave(0, 32),
            WAVEFORMATEX {
                nBlockAlign: 0,
                ..wave(3, 32)
            },
            WAVEFORMATEX {
                nSamplesPerSec: 0,
                ..wave(3, 32)
            },
        ] {
            assert!(Format::parse(bad, None).is_err());
        }
        assert!(stereo().packet(&[0; 7], 0).is_err());
    }
}
