//! Public-only preview state. No Studio, transport or output capability enters here.
use super::{
    Action, Direction, History, Look, Parameters, Permit, Scene, StatusError, scene_index, shuffle,
};
use crate::{
    engine::{Color, dim},
    studio::SCENES,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Clone, Copy, PartialEq, Eq)]
struct PublicScene(usize);

impl PublicScene {
    fn index(index: usize) -> Option<Self> {
        let scene = *SCENES.get(index)?;
        crate::local_api::public_scene(scene).then_some(Self(index))
    }

    fn from_scene(scene: Scene) -> Option<Self> {
        scene_index(scene).map(|(index, _)| Self(index))
    }

    fn scene(self) -> Scene {
        SCENES[self.0]
    }
}

#[derive(Deserialize)]
#[serde(try_from = "Action")]
pub(crate) struct PublicAction(pub(super) Action);

impl TryFrom<Action> for PublicAction {
    type Error = &'static str;

    fn try_from(action: Action) -> Result<Self, Self::Error> {
        let allowed = match action {
            Action::Effect { index } => PublicScene::index(index).is_some(),
            Action::Navigate { .. } | Action::Pause { .. } => true,
            _ => action.look_edit().is_some(),
        };
        allowed
            .then_some(Self(action))
            .ok_or("not a public lighting control")
    }
}

pub(crate) struct PublicPreview {
    scene: PublicScene,
    look: Look,
    history: History,
    paused: bool,
    thumbnail: Option<String>,
}

impl PublicPreview {
    pub(crate) fn new() -> Self {
        let scene = PublicScene::from_scene(Scene::Aurora).expect("Aurora is public");
        let mut history = History::default();
        history.commit(scene.scene(), None, false);
        Self {
            scene,
            look: Look::default_cover(scene.scene()),
            history,
            paused: false,
            thumbnail: None,
        }
    }

    pub(crate) fn snapshot(&mut self) -> Value {
        let scene = self.scene.scene();
        let parameters = Parameters::from_scene(scene);
        let [can_previous, can_next] = self.history.available();
        let cover = self.thumbnail.get_or_insert_with(|| thumbnail(&self.look));
        json!({
            "scene": self.scene.0, "sceneName": crate::i18n::english(scene.name()),
            "brightness": self.look.level, "paused": self.paused, "speed": self.look.speed,
            "colors": self.look.colors(), "vertical": self.look.vertical,
            "palette": parameters.palette([self.look.first, self.look.second]),
            "parameters": parameters, "output": "preview", "thumbnail": cover.as_str(),
            "canPrevious": can_previous, "canNext": can_next
        })
    }

    pub(crate) fn commit(
        &mut self,
        action: PublicAction,
        permit: &Permit,
        checked: impl FnOnce(u64) -> bool,
    ) -> Result<Value, StatusError> {
        if !matches!(permit.grant_clock, Some((_, false))) {
            return Err(StatusError::Denied);
        }
        permit.commit(checked, || self.apply(action.0))?;
        // The caller still checks the same lease before delivering this receipt.
        Ok(self.snapshot())
    }

    fn select(&mut self, scene: PublicScene, replay: Option<usize>) {
        self.scene = scene;
        self.look.scene = scene.scene();
        self.history.commit(self.look.scene, replay, true);
        self.paused = false;
    }

    fn pixels_key(&self) -> (PublicScene, Color, Color, u8, u8, bool) {
        let look = &self.look;
        (
            self.scene,
            look.first,
            look.second,
            look.level,
            look.speed,
            look.vertical,
        )
    }

    fn apply(&mut self, action: Action) -> Result<(), StatusError> {
        let pixels_before = self.pixels_key();
        match action {
            Action::Effect { index } => self.select(PublicScene(index), None),
            Action::Pause { paused } => self.paused = paused,
            Action::Navigate { direction } => {
                let current = self.scene.scene();
                let (scene, replay) = if matches!(direction, Direction::Random) {
                    (shuffle(current)?, None)
                } else {
                    let (cursor, scene) = self
                        .history
                        .step(current, direction)
                        .ok_or(StatusError::Busy)?;
                    (scene, Some(cursor))
                };
                self.select(
                    PublicScene::from_scene(scene).ok_or(StatusError::Invalid)?,
                    replay,
                );
            }
            edit => edit
                .look_edit()
                .ok_or(StatusError::Invalid)?
                .for_scene(self.scene.scene())?
                .apply(&mut self.look)?,
        }
        if self.pixels_key() != pixels_before {
            self.thumbnail = None;
        }
        Ok(())
    }
}

pub(super) fn thumbnail(look: &Look) -> String {
    let cover = look
        .draw_public_thumbnail(1.7)
        .map(|pixel| dim(pixel, look.level));
    STANDARD.encode(cover.as_slice().as_flattened())
}
