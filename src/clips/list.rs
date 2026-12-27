//! The list, its limits, its pins and the search in it.

use std::{
    io::Cursor,
    sync::Arc,
    time::{Duration, SystemTime},
};

pub const MOST: usize = 50;
pub const KEPT_FOR: Duration = Duration::from_secs(24 * 60 * 60);
pub const TEXT_MOST: usize = 1 << 20;
pub const PICTURE_MOST: usize = 8 << 20;
pub const PICTURES_MOST: usize = 64 << 20;
/// The small preview, twice as large as it is shown.
const SMALL: [u32; 2] = [192, 112];

pub struct Picture {
    pub png: Vec<u8>,
    pub size: [u32; 2],
    pub small: [usize; 2],
    /// The preview as red, green, blue and alpha.
    pub pixels: Vec<u8>,
}

impl Picture {
    pub fn read(png: Vec<u8>) -> Option<Self> {
        if png.len() > PICTURE_MOST {
            return None;
        }
        let mut reader =
            image::ImageReader::with_format(Cursor::new(&png), image::ImageFormat::Png);
        // A small file can claim to be a huge picture.
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(256 << 20);
        reader.limits(limits);
        let whole = reader.decode().ok()?;
        let small = whole.thumbnail(SMALL[0], SMALL[1]).to_rgba8();
        Some(Self {
            size: [whole.width(), whole.height()],
            small: [small.width() as usize, small.height() as usize],
            pixels: small.into_raw(),
            png,
        })
    }
}

#[derive(Clone)]
pub enum Content {
    Text(Arc<str>),
    Picture(Arc<Picture>),
}

impl Content {
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Text(a), Self::Text(b)) => a == b,
            (Self::Picture(a), Self::Picture(b)) => a.png == b.png,
            _ => false,
        }
    }

    fn picture_bytes(&self) -> usize {
        match self {
            Self::Picture(picture) => picture.png.len(),
            Self::Text(_) => 0,
        }
    }

    fn fits(&self) -> bool {
        match self {
            Self::Text(text) => !text.trim().is_empty() && text.len() <= TEXT_MOST,
            Self::Picture(picture) => picture.png.len() <= PICTURE_MOST,
        }
    }

    /// What the search looks in.
    fn words(&self) -> Arc<str> {
        match self {
            Self::Text(text) => text.to_lowercase().into(),
            Self::Picture(_) => "picture image".into(),
        }
    }
}

#[derive(Clone)]
pub struct Clip {
    /// Stays the same while the entry moves.
    pub id: u64,
    pub content: Content,
    pub at: SystemTime,
    pub pinned: bool,
    /// Made once, because the panel searches in every frame.
    words: Arc<str>,
}

/// The newest first.
pub struct History {
    clips: Vec<Clip>,
    given: u64,
}

impl History {
    pub const fn new() -> Self {
        Self {
            clips: Vec::new(),
            given: 0,
        }
    }

    fn entry(&mut self, content: Content, at: SystemTime, pinned: bool) -> Clip {
        self.given += 1;
        Clip {
            id: self.given,
            words: content.words(),
            content,
            at,
            pinned,
        }
    }

    /// Something that is there already moves to the top and keeps its pin.
    pub fn add(&mut self, content: Content, now: SystemTime) {
        if !content.fits() {
            return;
        }
        let clip = match self.position(|clip| clip.content.same(&content)) {
            Some(at) => Clip {
                at: now,
                ..self.clips.remove(at)
            },
            None => self.entry(content, now, false),
        };
        self.clips.insert(0, clip);
        self.trim(now);
    }

    /// Puts saved pins below what was copied since the start.
    pub fn restore(&mut self, saved: Vec<Content>, now: SystemTime) {
        for content in saved.into_iter().filter(Content::fits) {
            match self.position(|clip| clip.content.same(&content)) {
                Some(at) => self.clips[at].pinned = true,
                None => {
                    let clip = self.entry(content, now, true);
                    self.clips.push(clip);
                }
            }
        }
        self.trim(now);
    }

    fn position(&self, wanted: impl Fn(&Clip) -> bool) -> Option<usize> {
        self.clips.iter().position(wanted)
    }

    fn pictures(&self) -> usize {
        self.clips
            .iter()
            .map(|clip| clip.content.picture_bytes())
            .sum()
    }

    /// Drops what is too old or too much. Pinned entries stay.
    pub fn trim(&mut self, now: SystemTime) {
        self.clips.retain(|clip| {
            clip.pinned || now.duration_since(clip.at).unwrap_or_default() < KEPT_FOR
        });
        while self.clips.len() > MOST {
            let Some(oldest) = self.clips.iter().rposition(|clip| !clip.pinned) else {
                break;
            };
            self.clips.remove(oldest);
        }
        while self.pictures() > PICTURES_MOST {
            let oldest = self
                .clips
                .iter()
                .rposition(|clip| !clip.pinned && clip.content.picture_bytes() > 0);
            let Some(oldest) = oldest else { break };
            self.clips.remove(oldest);
        }
    }

    /// Moves it to the top and says what to put on the clipboard.
    pub fn choose(&mut self, id: u64, now: SystemTime) -> Option<Content> {
        let at = self.position(|clip| clip.id == id)?;
        let mut clip = self.clips.remove(at);
        clip.at = now;
        let content = clip.content.clone();
        self.clips.insert(0, clip);
        Some(content)
    }

    /// False when so much is pinned that nothing new would fit.
    pub fn pin(&mut self, id: u64, on: bool) -> bool {
        let Some(at) = self.position(|clip| clip.id == id) else {
            return true;
        };
        if on {
            let pinned = self.clips.iter().filter(|clip| clip.pinned);
            let (count, bytes) = pinned.fold((0, 0), |(count, bytes), clip| {
                (count + 1, bytes + clip.content.picture_bytes())
            });
            let more = self.clips[at].content.picture_bytes();
            let full =
                count + 1 >= MOST || (more > 0 && bytes + more > PICTURES_MOST - PICTURE_MOST);
            if full {
                return false;
            }
        }
        self.clips[at].pinned = on;
        true
    }

    pub fn remove(&mut self, id: u64) {
        self.clips.retain(|clip| clip.id != id);
    }

    /// Everything that is not pinned.
    pub fn clear(&mut self) {
        self.clips.retain(|clip| clip.pinned);
    }

    /// All of it, from memory. The saved pins stay where they are.
    pub fn forget(&mut self) {
        self.clips.clear();
    }

    pub fn pinned(&self) -> Vec<Content> {
        let pinned = self.clips.iter().filter(|clip| clip.pinned);
        pinned.map(|clip| clip.content.clone()).collect()
    }

    /// What the panel shows: pinned ones at the top, then the newest.
    pub fn search(&self, query: &str) -> Vec<Clip> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        let found = self
            .clips
            .iter()
            .filter(|clip| words.iter().all(|word| clip.words.contains(word.as_str())));
        let (mut top, rest): (Vec<_>, Vec<_>) = found.cloned().partition(|clip| clip.pinned);
        top.extend(rest);
        top
    }

    pub fn unpinned(&self) -> bool {
        self.clips.iter().any(|clip| !clip.pinned)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub fn text(value: &str) -> Content {
        Content::Text(value.into())
    }

    pub fn picture(bytes: usize, mark: u8) -> Content {
        Content::Picture(Arc::new(Picture {
            png: vec![mark; bytes],
            size: [1, 1],
            small: [1, 1],
            pixels: vec![0; 4],
        }))
    }

    fn at(seconds: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
    }

    fn texts(history: &History) -> Vec<String> {
        let all = history.search("");
        all.into_iter()
            .map(|clip| match clip.content {
                Content::Text(text) => text.to_string(),
                Content::Picture(picture) => format!("picture {}", picture.png[0]),
            })
            .collect()
    }

    fn id(history: &History, value: &str) -> u64 {
        history.search(value)[0].id
    }

    #[test]
    fn fifty_are_kept_and_the_oldest_goes_first() {
        let mut history = History::new();
        for number in 0..=MOST as u64 {
            history.add(text(&format!("n{number}")), at(number));
        }
        let all = texts(&history);
        assert_eq!(all.len(), MOST);
        assert_eq!((all[0].as_str(), all[49].as_str()), ("n50", "n1"));
    }

    #[test]
    fn a_day_later_only_pins_are_left() {
        let mut history = History::new();
        history.add(text("old"), at(0));
        history.add(text("kept"), at(0));
        assert!(history.pin(id(&history, "kept"), true));
        history.trim(at(KEPT_FOR.as_secs() - 1));
        assert_eq!(texts(&history).len(), 2);
        history.trim(at(KEPT_FOR.as_secs()));
        assert_eq!(texts(&history), ["kept"]);
    }

    #[test]
    fn too_large_and_empty_ones_are_left_out() {
        let mut history = History::new();
        history.add(text(&"a".repeat(TEXT_MOST + 1)), at(0));
        history.add(picture(PICTURE_MOST + 1, 1), at(0));
        history.add(text(" \n"), at(0));
        assert!(texts(&history).is_empty());
        history.add(text(&"a".repeat(TEXT_MOST)), at(0));
        history.add(picture(PICTURE_MOST, 1), at(0));
        assert_eq!(texts(&history).len(), 2);
    }

    #[test]
    fn all_pictures_together_stay_within_their_room() {
        let mut history = History::new();
        history.add(text("words"), at(0));
        for mark in 0..10 {
            history.add(picture(PICTURE_MOST, mark), at(0));
        }
        let all = texts(&history);
        assert_eq!(all.len(), PICTURES_MOST / PICTURE_MOST + 1);
        assert_eq!(all[0], "picture 9");
        assert_eq!(all.last().unwrap(), "words");
    }

    #[test]
    fn pins_leave_room_for_new_ones() {
        let mut history = History::new();
        for mark in 0..8 {
            history.add(picture(PICTURE_MOST, mark), at(0));
        }
        let ids: Vec<_> = history.search("").iter().map(|clip| clip.id).collect();
        let pinned = ids.iter().filter(|id| history.pin(**id, true)).count();
        assert_eq!(pinned, 7);
        history.add(picture(PICTURE_MOST, 99), at(0));
        assert_eq!(history.search("")[7].id, ids.len() as u64 + 1);
        history.forget();
        for number in 0..MOST {
            history.add(text(&number.to_string()), at(0));
        }
        let ids: Vec<_> = history.search("").iter().map(|clip| clip.id).collect();
        let pinned = ids.iter().filter(|id| history.pin(**id, true)).count();
        assert_eq!(pinned, MOST - 1);
    }

    #[test]
    fn a_chosen_one_and_one_copied_again_move_up() {
        let mut history = History::new();
        for word in ["one", "two", "three"] {
            history.add(text(word), at(0));
        }
        history.choose(id(&history, "one"), at(1));
        assert_eq!(texts(&history), ["one", "three", "two"]);
        history.add(text("two"), at(2));
        assert_eq!(texts(&history), ["two", "one", "three"]);
    }

    #[test]
    fn pins_are_on_top_and_survive_clear() {
        let mut history = History::new();
        for word in ["First line", "second"] {
            history.add(text(word), at(0));
        }
        history.add(picture(3, 7), at(0));
        history.pin(id(&history, "first"), true);
        assert_eq!(texts(&history), ["First line", "picture 7", "second"]);
        assert_eq!(history.search("LINE fir").len(), 1);
        assert_eq!(history.search("image").len(), 1);
        assert!(history.search("third").is_empty());
        history.clear();
        assert_eq!(texts(&history), ["First line"]);
        assert!(!history.unpinned());
        history.remove(id(&history, "first"));
        assert!(texts(&history).is_empty());
    }

    #[test]
    fn a_real_picture_gets_a_preview() {
        let mut png = Vec::new();
        let whole = image::RgbaImage::from_pixel(400, 100, image::Rgba([1, 2, 3, 255]));
        whole
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let picture = Picture::read(png).unwrap();
        assert_eq!((picture.size, picture.small), ([400, 100], [192, 48]));
        assert_eq!(picture.pixels.len(), 192 * 48 * 4);
        assert!(Picture::read(vec![1, 2, 3]).is_none());
    }
}
