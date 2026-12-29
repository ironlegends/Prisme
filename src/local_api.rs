//! API locale à la demande. Un seul message par connexion, traité par le minuteur de l’interface.
use crate::studio::{SCENES, Scene};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
mod mcp;
pub(crate) use mcp::mcp_stdio;
use std::ffi::CStr;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::*,
    Security::{Authorization::*, *},
    Storage::FileSystem::*,
    System::{
        Pipes::*,
        RemoteDesktop::ProcessIdToSessionId,
        SystemInformation::GetTickCount64,
        Threading::{GetCurrentProcess, OpenProcessToken},
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Status,
    Scene(Scene),
    SceneAt(Scene, u8),
    Brightness(u8),
    Color([u8; 3]),
    ColorAt([u8; 3], u8),
    Pause,
}

pub struct Status {
    pub scene: Scene,
    pub brightness: u8,
    pub paused: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    sent_ms: u64,
    args: Vec<String>,
}

const REQUEST_BYTES: usize = 512;
const RESPONSE_BYTES: usize = 16 * 1024;
const MAX_AGE_MS: u64 = 1000;

// Liste positive : une source ajoutée au studio reste inaccessible par défaut.
pub(crate) fn public_scene(scene: Scene) -> bool {
    matches!(
        scene,
        Scene::Aurora
            | Scene::Spectrum
            | Scene::Gradient
            | Scene::Solid
            | Scene::Breathe
            | Scene::Neon
            | Scene::Sweep
            | Scene::Flame
            | Scene::Ocean
            | Scene::Prism
            | Scene::Stars
            | Scene::Art(_)
    )
}
pub(crate) fn scenes() -> impl Iterator<Item = (usize, Scene)> {
    SCENES
        .into_iter()
        .enumerate()
        .filter(|&(_, scene)| public_scene(scene))
}

/// The v1 pipe keeps its original display names. The offline catalogue uses English.
pub fn catalogue() -> Value {
    json!({"effects": effect_rows(0, usize::MAX)})
}

fn describe((index, scene): (usize, Scene)) -> Value {
    json!({"index":index, "name":scene.name()})
}

fn decimal(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}
fn level(s: &str) -> Result<u8, String> {
    s.parse()
        .ok()
        .filter(|v| decimal(s) && *v <= 100)
        .ok_or_else(|| "Brightness must be between 0 and 100.".into())
}

fn page_args(args: &[String]) -> Option<(usize, usize)> {
    let [op, offset, limit] = args else {
        return None;
    };
    if op != "effects" || !decimal(offset) || !decimal(limit) {
        return None;
    }
    let offset = offset.parse().ok()?;
    let limit = limit.parse().ok()?;
    (offset < scenes().count() && (1..=40).contains(&limit)).then_some((offset, limit))
}

pub(crate) fn effect_row((index, scene): (usize, Scene)) -> Value {
    json!({"index":index,"name":crate::i18n::english(scene.name())})
}

pub(crate) fn effect_rows(offset: usize, limit: usize) -> Vec<Value> {
    scenes().skip(offset).take(limit).map(effect_row).collect()
}
fn page(offset: usize, limit: usize) -> Value {
    let effects = effect_rows(offset, limit);
    let end = offset + effects.len();
    json!({"effects":effects,"next":(end<scenes().count()).then_some(end)})
}

// La liste statique est la seule réponse qui ne consulte pas l’interface.
fn parse(args: &[String]) -> Result<Option<Command>, String> {
    const USAGE: &str = "Use --api status, status-lite, scenes, effects OFFSET COUNT, scene ID_OR_NAME [LEVEL], brightness LEVEL, color RRGGBB [LEVEL] or pause.";
    let command = match args {
        [op] if matches!(op.as_str(), "status" | "status-lite") => Command::Status,
        [op] if op == "scenes" => return Ok(None),
        [op] if op == "pause" => Command::Pause,
        [op, n] if op == "brightness" => Command::Brightness(level(n)?),
        [_, _, _] if page_args(args).is_some() => return Ok(None),
        [op, _, n] if matches!(op.as_str(), "scene" | "color") => {
            let brightness = level(n)?;
            match parse(&args[..2])? {
                Some(Command::Scene(s)) => Command::SceneAt(s, brightness),
                Some(Command::Color(c)) => Command::ColorAt(c, brightness),
                _ => return Err("Invalid command.".into()),
            }
        }
        [op, hex]
            if op == "color" && hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) =>
        {
            let [_, r, g, b] = u32::from_str_radix(hex, 16)
                .map_err(|_| "Invalid color.")?
                .to_be_bytes();
            Command::Color([r, g, b])
        }
        [op, name] if op == "scene" && name.len() <= 128 => {
            let item = if decimal(name) {
                let index = name.parse::<usize>().map_err(|_| "Invalid effect index.")?;
                scenes().find(|&(i, _)| i == index)
            } else {
                let name = name.to_lowercase();
                scenes()
                    .find(|(_, s)| s.name().to_lowercase() == name)
                    .or_else(|| {
                        let mut matching = scenes()
                            .filter(|(_, s)| crate::i18n::english(s.name()).to_lowercase() == name);
                        let item = matching.next()?;
                        matching.next().is_none().then_some(item)
                    })
            };
            Command::Scene(item.ok_or("Effect unavailable. See --api scenes.")?.1)
        }
        _ => return Err(USAGE.into()),
    };
    Ok(Some(command))
}

fn respond(
    bytes: &[u8],
    now: impl FnOnce() -> u64,
    apply: impl FnOnce(Command) -> Result<Status, String>,
) -> Value {
    if bytes.len() > REQUEST_BYTES || bytes.trim_ascii_start().first() != Some(&b'{') {
        return json!({"error":"Invalid request."});
    }
    let Ok(request) = serde_json::from_slice::<Request>(bytes) else {
        return json!({"error":"Invalid request."});
    };
    let parsed = parse(&request.args);
    if !matches!(now().checked_sub(request.sent_ms), Some(0..=MAX_AGE_MS)) {
        return json!({"error":"Request expired."});
    }
    match parsed {
        Ok(None) => {
            if let Some((offset, limit)) = page_args(&request.args) {
                let mut result = page(offset, limit);
                result["ok"] = json!(true);
                result
            } else {
                json!({"ok":true, "scenes":scenes().map(describe).collect::<Vec<_>>()})
            }
        }
        Ok(Some(command)) => match apply(command) {
            Ok(status) if request.args[0] == "status-lite" => json!({
                "ok":true,"scene":scenes().find(|(_,s)|*s==status.scene).map(|(i,_)|i),
                "brightness":status.brightness,"paused":status.paused
            }),
            Ok(status) => json!({
                "ok": true,
                "scene": scenes().find(|(_, s)| *s == status.scene).map(describe),
                "brightness":status.brightness,
                "paused":status.paused,
            }),
            // Ne jamais relayer une erreur interne (profil, chemin, pilote…).
            Err(_) => json!({"error":"Prisme refused the command."}),
        },
        Err(message) => json!({"error":message}),
    }
}

const RIGHTS: u32 = FILE_GENERIC_READ | FILE_WRITE_DATA | FILE_WRITE_ATTRIBUTES;
const MODE: u32 = PIPE_READMODE_MESSAGE | PIPE_NOWAIT;
const UNAVAILABLE: &str = "Local API unavailable. Turn it on in Prisme for this session.";
const UNTRUSTED: &str = "Impossible de vérifier le compte ou la session Windows.";

fn ticks() -> u64 {
    // SAFETY: horloge Windows commune au serveur et au client, sans pointeur.
    unsafe { GetTickCount64() }
}

// SAFETY: sid doit rester valide pendant la conversion par Windows.
unsafe fn sid_text(sid: PSID) -> Result<String, String> {
    let mut text = null_mut();
    // SAFETY: ConvertSidToStringSidA alloue une chaîne ASCII terminée par zéro.
    unsafe {
        if sid.is_null() || ConvertSidToStringSidA(sid, &mut text) == 0 {
            return Err(UNTRUSTED.into());
        }
        let result = CStr::from_ptr(text.cast()).to_string_lossy().into_owned();
        LocalFree(text.cast());
        Ok(result)
    }
}

struct Identity {
    sid: String,
    session: u32,
}

impl Identity {
    fn current() -> Result<Self, String> {
        let mut token = null_mut();
        let mut session = 0;
        // SAFETY: le jeton est fermé par OwnedHandle. Le tampon est aligné pour
        // TOKEN_USER et assez grand pour la structure et le SID de taille maximale.
        unsafe {
            if ProcessIdToSessionId(std::process::id(), &mut session) == 0
                || OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0
            {
                return Err(UNTRUSTED.into());
            }
            let token = OwnedHandle::from_raw_handle(token);
            let mut data = [0usize; 32];
            let mut len = 0;
            if GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                data.as_mut_ptr().cast(),
                size_of_val(&data) as u32,
                &mut len,
            ) == 0
            {
                return Err(UNTRUSTED.into());
            }
            let user = &*data.as_ptr().cast::<TOKEN_USER>();
            Ok(Self {
                sid: sid_text(user.User.Sid)?,
                session,
            })
        }
    }

    fn name(&self) -> Vec<u16> {
        let name = format!(r"\\.\pipe\Prisme-light-v1-{}-{}", self.session, self.sid);
        #[cfg(feature = "studio-lab")]
        let name = format!("{name}-banc");
        // Chaque test possède son canal, sans contacter un éventuel Prisme ouvert.
        #[cfg(test)]
        let name = format!(
            "{name}-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        );
        name.encode_utf16().chain([0]).collect()
    }

    fn verify_server(&self, pipe: HANDLE) -> Result<(), String> {
        let mut owner = null_mut();
        let mut descriptor = null_mut();
        let mut session = 0;
        // SAFETY: le SID appartient au descripteur rendu par GetSecurityInfo.
        unsafe {
            if GetNamedPipeServerSessionId(pipe, &mut session) == 0
                || session != self.session
                || GetSecurityInfo(
                    pipe,
                    SE_KERNEL_OBJECT,
                    OWNER_SECURITY_INFORMATION,
                    &mut owner,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    &mut descriptor,
                ) != ERROR_SUCCESS
            {
                return Err(UNTRUSTED.into());
            }
            let actual = sid_text(owner);
            LocalFree(descriptor);
            if actual? != self.sid {
                return Err(UNTRUSTED.into());
            }
        }
        Ok(())
    }
}

pub struct Server {
    pipe: OwnedHandle,
    session: u32,
    since: Option<Instant>,
    replied: bool,
}

impl Server {
    pub fn start() -> Result<Self, String> {
        let user = Identity::current()?;
        let name = user.name();
        let pipe = private_channel(
            &name,
            MODE,
            RESPONSE_BYTES as u32,
            REQUEST_BYTES as u32,
            &user.sid,
        )?;
        Ok(Self {
            pipe,
            session: user.session,
            since: None,
            replied: false,
        })
    }
}
pub(crate) fn rgb_channel(name: &[u16]) -> Result<OwnedHandle, String> {
    private_channel(name, MODE, 256, 256, &Identity::current()?.sid)
}

fn private_channel(
    name: &[u16],
    mode: u32,
    out_size: u32,
    in_size: u32,
    sid: &str,
) -> Result<OwnedHandle, String> {
    // Propriétaire explicite et DACL protégée. Pas de FILE_CREATE_PIPE_INSTANCE.
    let sddl = format!("O:{0}D:P(A;;0x{RIGHTS:x};;;{0})\0", sid);
    let mut descriptor = null_mut();
    // SAFETY: le descripteur reste valide jusqu’au retour de CreateNamedPipeW.
    let pipe = unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorA(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        ) == 0
        {
            return Err(UNTRUSTED.into());
        }
        let attrs = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        let raw = CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_MESSAGE | PIPE_REJECT_REMOTE_CLIENTS | mode,
            1,
            out_size,
            in_size,
            0,
            &attrs,
        );
        LocalFree(descriptor);
        if raw == INVALID_HANDLE_VALUE {
            return Err("Canal indisponible ou déjà utilisé par une autre instance.".into());
        }
        OwnedHandle::from_raw_handle(raw)
    };
    Ok(pipe)
}

impl Server {
    fn disconnect(&mut self) {
        let pipe = self.pipe.as_raw_handle();
        // SAFETY: canal synchrone non bloquant. Ne jamais attendre la lecture du client.
        unsafe {
            DisconnectNamedPipe(pipe);
            ConnectNamedPipe(pipe, null_mut());
        }
        self.since = None;
        self.replied = false;
    }

    pub fn poll(&mut self, apply: impl FnOnce(Command) -> Result<Status, String>) {
        let pipe = self.pipe.as_raw_handle();
        // SAFETY: PIPE_NOWAIT. ERROR_PIPE_CONNECTED est le seul état connecté.
        unsafe {
            if ConnectNamedPipe(pipe, null_mut()) != 0 {
                return;
            }
            match GetLastError() {
                ERROR_PIPE_LISTENING => return,
                ERROR_PIPE_CONNECTED => {}
                _ => return self.disconnect(),
            }
        }
        let since = self.since.get_or_insert_with(Instant::now);
        if since.elapsed() >= Duration::from_secs(2) {
            return self.disconnect();
        }
        // Attendre la fermeture du client pour ne pas jeter sa réponse non lue.
        if self.replied {
            return;
        }
        let mut bytes = [0; REQUEST_BYTES];
        let data = match receive(&self.pipe, &mut bytes) {
            Ok(Some(data)) => data,
            Ok(None) => return,
            Err(_) => return self.disconnect(),
        };
        let mut session = 0;
        // SAFETY: vérifier à nouveau la présence du client après la lecture.
        unsafe {
            if GetNamedPipeClientSessionId(pipe, &mut session) == 0
                || session != self.session
                || ConnectNamedPipe(pipe, null_mut()) != 0
                || GetLastError() != ERROR_PIPE_CONNECTED
            {
                return self.disconnect();
            }
        }
        let reply = respond(data, ticks, apply).to_string();
        if reply.len() > RESPONSE_BYTES || !send(&self.pipe, reply.as_bytes()) {
            return self.disconnect();
        }
        self.replied = true;
    }
}

fn send(handle: &OwnedHandle, bytes: &[u8]) -> bool {
    let mut sent = 0;
    // SAFETY: écriture synchrone de l’unique message dans le tampon fourni.
    unsafe {
        WriteFile(
            handle.as_raw_handle(),
            bytes.as_ptr(),
            bytes.len() as u32,
            &mut sent,
            null_mut(),
        ) != 0
            && sent as usize == bytes.len()
    }
}

fn receive<'a>(handle: &OwnedHandle, bytes: &'a mut [u8]) -> Result<Option<&'a [u8]>, String> {
    let mut read = 0;
    // SAFETY: lecture synchrone bornée. Un message tronqué est toujours rejeté.
    unsafe {
        if ReadFile(
            handle.as_raw_handle(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            &mut read,
            null_mut(),
        ) != 0
        {
            Ok(Some(&bytes[..read as usize]))
        } else if GetLastError() == ERROR_NO_DATA {
            Ok(None)
        } else {
            Err("Connection lost or message too long.".into())
        }
    }
}

#[cfg(test)]
fn connect() -> Result<OwnedHandle, String> {
    connect_until(&|| false)
}
fn connect_until(stop: &impl Fn() -> bool) -> Result<OwnedHandle, String> {
    let user = Identity::current()?;
    let name = user.name();
    let started = Instant::now();
    loop {
        if stop() {
            return Err(UNAVAILABLE.into());
        }
        // SAFETY: chemin local fixe et terminé par zéro. Le serveur ne peut
        // pas emprunter l’identité du processus client, même en cas d’usurpation.
        unsafe {
            let raw = CreateFileW(
                name.as_ptr(),
                RIGHTS,
                0,
                null(),
                OPEN_EXISTING,
                SECURITY_SQOS_PRESENT | SECURITY_ANONYMOUS,
                null_mut(),
            );
            if raw != INVALID_HANDLE_VALUE {
                let pipe = OwnedHandle::from_raw_handle(raw);
                user.verify_server(raw)?;
                if SetNamedPipeHandleState(raw, &MODE, null(), null()) == 0 {
                    return Err("Unsupported pipe mode.".into());
                }
                return Ok(pipe);
            }
            if GetLastError() != ERROR_PIPE_BUSY || started.elapsed() >= Duration::from_millis(500)
            {
                return Err(UNAVAILABLE.into());
            }
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

fn wire_args(args: &[String]) -> Result<Vec<String>, String> {
    if let Some(Command::Scene(scene) | Command::SceneAt(scene, _)) = parse(args)? {
        let index = scenes()
            .find(|(_, s)| *s == scene)
            .ok_or("Unknown effect.")?
            .0;
        let mut wire = args.to_vec();
        wire[1] = index.to_string();
        return Ok(wire);
    }
    Ok(args.to_owned())
}
pub fn cli(args: &[String]) -> Result<Value, String> {
    exchange(args, &|| false)
}
fn exchange(args: &[String], stop: &impl Fn() -> bool) -> Result<Value, String> {
    let args = wire_args(args)?;
    let pipe = connect_until(stop)?;
    let request = Request {
        sent_ms: ticks(),
        args,
    };
    let bytes = serde_json::to_vec(&request).map_err(|_| "Invalid request.")?;
    if bytes.len() > REQUEST_BYTES || stop() || !send(&pipe, &bytes) {
        return Err("Could not send the command.".into());
    }
    let mut response = [0; RESPONSE_BYTES];
    while !stop() && ticks() - request.sent_ms < MAX_AGE_MS + 500 {
        if let Some(bytes) = receive(&pipe, &mut response)? {
            let value: Value = serde_json::from_slice(bytes).map_err(|_| "Invalid response.")?;
            if value["ok"] == true {
                return Ok(value);
            }
            return Err(value["error"]
                .as_str()
                .unwrap_or("Invalid response.")
                .into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Err("Prisme did not reply in time. Check its state.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(args: &[&str]) -> Result<Option<Command>, String> {
        parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    fn status_reply(scene: Scene, brightness: u8, paused: bool) -> Status {
        Status {
            scene,
            brightness,
            paused,
        }
    }

    #[test]
    fn accepts_only_the_documented_operations_and_bounded_values() {
        assert_eq!(command(&["status"]), Ok(Some(Command::Status)));
        assert_eq!(command(&["scenes"]), Ok(None));
        assert_eq!(command(&["pause"]), Ok(Some(Command::Pause)));
        assert_eq!(
            command(&["color", "00cAFf"]),
            Ok(Some(Command::Color([0, 202, 255])))
        );
        for level in [0, 100] {
            assert_eq!(
                command(&["brightness", &level.to_string()]),
                Ok(Some(Command::Brightness(level)))
            );
        }
        for invalid in [
            &[][..],
            &["pause", "off"],
            &["start"],
            &["resume"],
            &["profile", "studio"],
            &["brightness", "101"],
            &["brightness", "-1"],
            &["brightness", "+1"],
            &["color", "+12345"],
            &["color", "abc"],
            &["color", "ffé77"],
            &["scene", ""],
            &["scene", "4096"],
            &["scene", "2", "force"],
        ] {
            assert!(command(invalid).is_err(), "{invalid:?}");
        }
    }

    #[test]
    fn compact_status_and_english_pages_are_bounded_and_private() {
        let status = respond(
            br#"{"sent_ms":5,"args":["status-lite"]}"#,
            || 5,
            |cmd| {
                assert_eq!(cmd, Command::Status);
                Ok(status_reply(Scene::Aurora, 29, false))
            },
        );
        assert_eq!(
            status,
            json!({"ok":true,"scene":1,"brightness":29,"paused":false})
        );
        let page = respond(
            br#"{"sent_ms":5,"args":["effects","0","2"]}"#,
            || 5,
            |_| panic!(),
        );
        assert_eq!(
            page["effects"][0],
            json!({"index":1,"name":"Northern lights"})
        );
        assert_eq!(page["effects"].as_array().unwrap().len(), 2);
        assert_eq!(page["next"], 2);
        for input in [
            ["effects", "0", "0"],
            ["effects", "0", "41"],
            ["effects", "999999", "3"],
            ["effects", "+0", "4"],
            ["scene", "12", "10"],
            ["color", "888888", "101"],
            ["brightness", "10", "30"],
        ] {
            assert!(command(&input).is_err(), "{input:?}");
        }
    }

    #[test]
    fn combined_scene_and_color_have_only_one_wire_command() {
        for (input, wire) in [
            (["scene", "Northern lights", "32"], ["scene", "1", "32"]),
            (["color", "aaffcc", "0"], ["color", "aaffcc", "0"]),
        ] {
            let args = wire_args(&input.map(str::to_owned)).unwrap();
            assert_eq!(args, wire);
            let bytes = serde_json::to_vec(&Request { sent_ms: 20, args }).unwrap();
            let result = respond(
                &bytes,
                || 21,
                |cmd| {
                    assert_eq!(
                        cmd,
                        if wire[0] == "scene" {
                            Command::SceneAt(Scene::Aurora, 32)
                        } else {
                            Command::ColorAt([170, 255, 204], 0)
                        }
                    );
                    Ok(status_reply(Scene::Aurora, 20, false))
                },
            );
            assert_eq!(result["ok"], true);
        }
    }

    #[test]
    fn english_scene_commands_use_the_same_allowlist_as_stable_scene_ids() {
        assert_eq!(
            command(&["scene", "Northern lights"]),
            Ok(Some(Command::Scene(Scene::Aurora)))
        );
        assert_eq!(
            command(&["scene", "SOLID COLOR"]),
            Ok(Some(Command::Scene(Scene::Solid)))
        );
        for name in [
            "Screen ambience",
            "Camera",
            "Audio",
            "GPU temperature",
            "Game",
            "Video track",
        ] {
            assert!(command(&["scene", name]).is_err(), "{name}");
        }
    }
    #[test]
    fn v1_clients_send_stable_scene_numbers_to_older_servers() {
        for name in ["Aurore boréale", "Northern lights", "1"] {
            assert_eq!(
                wire_args(&["scene".into(), name.into()]).unwrap(),
                ["scene", "1"]
            );
        }
        assert!(wire_args(&["scene".into(), "Camera".into()]).is_err());
        assert_eq!(
            wire_args(&["brightness".into(), "30".into()]).unwrap(),
            ["brightness", "30"]
        );
    }
    #[test]
    fn every_listed_english_effect_selects_its_own_scene() {
        let mut ambiguous = vec![];
        for (_, scene) in scenes() {
            let name = crate::i18n::english(scene.name());
            if command(&["scene", name]) != Ok(Some(Command::Scene(scene))) {
                ambiguous.push((name, scene.name()));
            }
        }
        assert_eq!(ambiguous, vec![]);
    }
    #[test]
    fn lists_stable_ids_and_excludes_all_capture_media_and_sensor_sources() {
        let listing = respond(
            br#"{"sent_ms":100,"args":["scenes"]}"#,
            || 110,
            |_| panic!(),
        );
        let items = listing["scenes"].as_array().unwrap();
        assert_eq!(items[0], json!({"index":1,"name":"Aurore boréale"}));
        assert_eq!(
            command(&["scene", "1"]),
            Ok(Some(Command::Scene(Scene::Aurora)))
        );
        assert_eq!(
            command(&["scene", "AURORE BORÉALE"]),
            Ok(Some(Command::Scene(Scene::Aurora)))
        );
        for blocked in [
            Scene::Screen,
            Scene::Camera,
            Scene::Audio,
            Scene::Heat,
            Scene::Game,
            Scene::Timeline,
        ] {
            let index = SCENES.iter().position(|s| *s == blocked).unwrap();
            assert!(command(&["scene", blocked.name()]).is_err());
            assert!(command(&["scene", &index.to_string()]).is_err());
            assert!(items.iter().all(|v| v["index"] != index));
        }
        for item in items {
            let by_index = command(&["scene", &item["index"].to_string()]).unwrap();
            assert_eq!(
                Some(Command::Scene(
                    SCENES[item["index"].as_u64().unwrap() as usize]
                )),
                by_index
            );
            assert_eq!(
                by_index,
                command(&["scene", item["name"].as_str().unwrap()]).unwrap()
            );
        }
    }

    #[test]
    fn status_hides_private_sources_and_internal_errors() {
        let status = br#"{"sent_ms":100,"args":["status"]}"#;
        assert_eq!(
            respond(
                status,
                || 110,
                |_| Ok(status_reply(Scene::Camera, 37, false))
            ),
            json!({"ok":true,"scene":null,"brightness":37,"paused":false})
        );
        let error = respond(status, || 110, |_| Err("secret".to_owned()));
        assert!(error["error"].is_string());
        assert!(!error.to_string().contains("secret"));
    }

    #[test]
    fn invalid_or_outdated_messages_never_reach_the_application() {
        for invalid in [
            r#"[2000,["pause"]]"#,
            r#"{"sent_ms":1,"args":["pause"]}"#,
            r#"{"sent_ms":2001,"args":["pause"]}"#,
            r#"{"sent_ms":2000,"args":["pause"],"activate":true}"#,
            r#"{"sent_ms":2000,"args":["status"],"args":["pause"]}"#,
            r#"{"sent_ms":2000,"args":["scene","12"]}"#,
            r#"{"sent_ms":2000,"args":["start"]}"#,
            r#"{"args":["pause"]}"#,
            r#"{"sent_ms":2000,"args":["pause"]}{}"#,
        ] {
            assert!(
                respond(invalid.as_bytes(), || 2000, |_| panic!())["error"].is_string(),
                "{invalid}"
            );
        }
    }

    #[test]
    fn local_cli_round_trip_on_a_private_pipe_then_immediate_shutdown() {
        use std::sync::atomic::{AtomicBool, Ordering};

        let mut server = Server::start().unwrap();
        assert!(Server::start().is_err());
        let stop = AtomicBool::new(false);
        let result = std::thread::scope(|scope| {
            let stop = &stop;
            let worker = scope.spawn(move || {
                let mut seen = vec![];
                let started = Instant::now();
                while !stop.load(Ordering::Relaxed) && started.elapsed() < Duration::from_secs(6) {
                    server.poll(|cmd| {
                        seen.push(cmd);
                        Ok(status_reply(Scene::Solid, 55, true))
                    });
                    std::thread::sleep(Duration::from_millis(5));
                }
                seen
            });
            let status = cli(&["color".into(), "cd0081".into()]);
            let listing = cli(&["scenes".into()]);
            let pause = cli(&["pause".into()]);
            stop.store(true, Ordering::Relaxed);
            (status, listing, pause, worker.join().unwrap())
        });
        assert_eq!(
            result.0.unwrap(),
            json!({"ok":true, "scene":{"index":4,"name":"Couleur fixe"},"brightness":55,"paused":true})
        );
        assert!(result.1.unwrap()["scenes"].as_array().unwrap().len() >= 11);
        assert_eq!(result.2.unwrap()["paused"], true);
        assert_eq!(
            result.3,
            vec![Command::Color([205, 0, 129]), Command::Pause]
        );
        assert!(cli(&["status".into()]).is_err());
        assert!(Server::start().is_ok());
    }

    #[test]
    fn closed_or_oversized_or_expired_messages_cannot_trigger_a_late_action() {
        let mut server = Server::start().unwrap();
        let message = || {
            json!({"sent_ms":ticks(),"args":["pause"]})
                .to_string()
                .into_bytes()
        };
        let abandoned = connect().unwrap();
        assert!(send(&abandoned, &message()));
        drop(abandoned);
        for _ in 0..3 {
            server.poll(|_| panic!("Disconnected client"));
        }

        let mut too_long = message();
        too_long.resize(REQUEST_BYTES + 1, b' ');
        assert!(respond(&too_long, ticks, |_| panic!())["error"].is_string());
        for payload in [too_long, br#"{"sent_ms":0,"args":["pause"]}"#.to_vec()] {
            let client = connect().unwrap();
            assert!(send(&client, &payload) || payload.len() > REQUEST_BYTES);
            for _ in 0..3 {
                server.poll(|_| panic!("Rejected request"));
            }
            drop(client);
            for _ in 0..3 {
                server.poll(|_| panic!("Late request"));
            }
        }
        let client = connect().unwrap();
        assert!(send(&client, &message()));
        let began = Instant::now();
        drop(server);
        assert!(began.elapsed() < Duration::from_millis(200));
        drop(client);
    }

    #[test]
    fn expiry_and_revocation_do_not_leave_pending_requests() {
        let mut server = Server::start().unwrap();
        let started = Instant::now();
        let result = cli(&["pause".into()]);
        assert!(result.is_err());
        assert!(started.elapsed() < Duration::from_secs(4));
        server.poll(|_| panic!("Expired request"));
        let _client = connect().unwrap();
        drop(server);
        assert!(
            Server::start().is_ok(),
            "A stale client blocks reactivation"
        );
    }

    #[test]
    fn rejects_the_wrong_owner_and_session_and_scopes_the_live_acl_to_one_user() {
        let server = Server::start().unwrap();
        let pipe = connect().unwrap();
        let mut user = Identity::current().unwrap();
        user.verify_server(pipe.as_raw_handle()).unwrap();
        user.session ^= 1;
        assert!(user.verify_server(pipe.as_raw_handle()).is_err());
        user.session ^= 1;
        let sid = std::mem::take(&mut user.sid);
        assert!(user.verify_server(pipe.as_raw_handle()).is_err());

        let mut acl = null_mut();
        let mut descriptor = null_mut();
        // SAFETY: l’ACE et le SID pointent dans le descripteur détenu par ce test.
        unsafe {
            assert_eq!(
                GetSecurityInfo(
                    server.pipe.as_raw_handle(),
                    SE_KERNEL_OBJECT,
                    DACL_SECURITY_INFORMATION,
                    null_mut(),
                    null_mut(),
                    &mut acl,
                    null_mut(),
                    &mut descriptor
                ),
                ERROR_SUCCESS
            );
            assert!(!acl.is_null());
            assert_eq!((*acl).AceCount, 1);
            let mut ace = null_mut();
            assert_ne!(GetAce(acl, 0, &mut ace), 0);
            let entry = &*ace.cast::<ACCESS_ALLOWED_ACE>();
            assert_eq!(entry.Header.AceType, 0);
            assert_eq!(entry.Mask & FILE_CREATE_PIPE_INSTANCE, 0);
            assert_eq!(
                sid_text(std::ptr::addr_of!(entry.SidStart).cast_mut().cast()).unwrap(),
                sid
            );
            LocalFree(descriptor);
        }
    }

    #[test]
    fn a_connection_can_only_dispatch_one_command_and_cannot_monopolize_the_pipe() {
        let mut server = Server::start().unwrap();
        let client = connect().unwrap();
        let pause = json!({"sent_ms":ticks(),"args":["pause"]}).to_string();
        assert!(send(&client, pause.as_bytes()));
        assert!(send(&client, pause.as_bytes()));
        let mut calls = 0;
        for _ in 0..3 {
            server.poll(|cmd| {
                assert_eq!(cmd, Command::Pause);
                calls += 1;
                Ok(status_reply(Scene::Solid, 55, true))
            });
        }
        assert_eq!(calls, 1);
        server.since = Some(Instant::now() - Duration::from_secs(3));
        server.poll(|_| panic!("Second request"));
        assert!(connect().is_ok());
        drop(client);
    }
}
