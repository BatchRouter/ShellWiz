//! What is behind the icons, as a part of a look.
use crate::{
    control,
    desktop_picture::{Mode, Own, file, schema},
    pages::background::native::{self, Change},
};
use serde_json::{Value, json};
use std::path::PathBuf;

/// How the system can lay a picture. Anything else is not from us.
const FITS: [&str; 6] = [
    "zoom",
    "scaled",
    "stretched",
    "centered",
    "wallpaper",
    "spanned",
];

#[derive(Clone, Debug)]
pub struct Behind {
    pub own: Own,
    /// The system's picture, for `Mode::System`.
    pub picture: Option<PathBuf>,
    pub fit: String,
}

impl Behind {
    /// `None` on a desktop that keeps its background somewhere else, unless
    /// something of ours is shown there.
    pub fn now() -> Option<Self> {
        let own = Own::load();
        let Some(schema) = schema() else {
            return (own.mode != Mode::System).then(|| Self {
                own,
                picture: None,
                fit: String::new(),
            });
        };
        let picture = control::get(schema, "picture-uri").ok();
        Some(Self {
            own,
            picture: picture.and_then(|uri| file(&uri)),
            fit: control::get(schema, "picture-options").unwrap_or_default(),
        })
    }

    pub fn same(&self, other: &Self) -> bool {
        let (one, two) = (&self.own, &other.own);
        one.mode == two.mode
            && match one.mode {
                Mode::System => self.picture == other.picture && self.fit == other.fit,
                Mode::Color => one.color == two.color,
                Mode::Folder => one.folder == two.folder && one.minutes == two.minutes,
                Mode::Displays => one.displays == two.displays,
                Mode::Ours => one.ours == two.ours,
                Mode::Video => one.video == two.video,
            }
    }

    pub fn put(&self) -> Result<(), String> {
        if self.own.mode == Mode::System
            && let Some(picture) = &self.picture
        {
            if !picture.is_file() {
                return Err("The picture of this look is gone, so the one you have stays.".into());
            }
            native::apply(Change::Picture(picture.clone()))?;
            if let Some(fit) = FITS.into_iter().find(|fit| *fit == self.fit) {
                native::apply(Change::Fit(fit))?;
            }
        }
        // The lock screen has a choice of its own.
        native::apply(Change::Own(Own {
            lock: Own::load().lock,
            ..self.own.clone()
        }))
    }

    pub fn json(&self) -> Value {
        let mut all = self.own.json();
        all["picture"] = json!(self.picture.as_ref().and_then(|path| path.to_str()));
        all["fit"] = json!(self.fit);
        all
    }

    pub fn read(value: &Value) -> Self {
        let text = |name: &str| value.get(name).and_then(Value::as_str);
        Self {
            own: Own::read(value),
            picture: text("picture").map(PathBuf::from),
            fit: text("fit").unwrap_or_default().to_owned(),
        }
    }
}
