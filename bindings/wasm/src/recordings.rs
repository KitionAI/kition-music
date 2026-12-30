//! The audio files of a song's recordings. The song names them by their hash; the bytes are here: from
//! the song's own file, from a command, or handed over by the page, which has them from its host. What
//! is held of them is no part of the song's state, so none of this is an edit or a step to undo.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kition_kit::kdm::Origin;
use kition_kit::kdm::asset::{AssetRef, asset_hash_of, asset_ref, sha256_hex};
use kition_kit::kdm::tick::TICKS_PER_SECOND;
use kition_media_music::Sounds;
use kition_media_music::synth::Sound;
use kition_media_playback::audio::decode_within;
use kition_media_playback::{Container, MediaError};
use kition_music_kdm::file::Assets;
use kition_music_kdm::validate::MAX_RECORDING;
use kition_music_kdm::{Recording, SongModel, TrackKind, types};
use kition_music_model::Edit;
use kition_music_model::params::{Params, named, typed};
use kition_music_model::play;
use kition_music_model::recordings::{MAX_FILES, MAX_RECORDED, add, check_length, check_size, check_sizes, heard_of, no_room, played_by, recorded};
use kition_music_model::score::{instrument_key, is_recorded, sound_key};
use serde_json::{Value, json};

use crate::files::invalid;
use crate::{MusicDocument, instruments, object};

/// The files a recording is read from.
pub const SOUND_FILES: &[&str] = &["wav", "aif", "aiff", "mp3", "m4a", "aac", "flac", "ogg", "opus"];

/// How many samples of a side are one stretch of [`MusicDocument::sound_peaks`].
const STRETCH: usize = 256;

/// How far the length of a file may be from the one its recording says, in ticks: a tenth of a second.
/// Two readers of one file may count what is before its first and after its last sound differently.
const SLACK: i64 = TICKS_PER_SECOND / 10;

/// An audio file.
#[derive(Clone)]
pub(crate) struct File {
    bytes: Arc<Vec<u8>>,
    /// Whether the song's file carries it: it came from there or with a command. One that a host keeps is
    /// not in there, and only such a one can be asked for again.
    carried: bool,
    /// Which one it was to arrive: the lowest is the oldest.
    arrived: u64,
    /// How it waits for a recording to name it, when a page handed it over for one.
    waits: Option<Waits>,
    /// Whether a recording of the song names it.
    named: bool,
    /// Whether an edit made that so, or made it so no more: a step to undo or redo may name it. Reading the
    /// song again from its file is no step.
    stepped: bool,
}

impl File {
    /// Whether it may go when nothing names it: a host has it, and no import is about to name it.
    fn is_free(&self) -> bool {
        !self.carried && self.waits.is_none_or(|waits| waits.passed)
    }

    /// Whether it is here for a command that is about to run: it takes no room until that names it.
    fn is_staged(&self) -> bool {
        self.waits.is_some_and(|waits| waits.duration.is_none() && !waits.passed)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Waits {
    /// How long it sounds, in ticks, which are kept for it in the hour a song has. One that was only staged
    /// ([`MusicDocument::stage_asset`]) has none of it.
    duration: Option<i64>,
    /// Whether an edit was made since that does not name it. Another may still, as when a person goes on
    /// working while files are read; it gives way when there is no room for the next one.
    passed: bool,
}

/// A file as sound: how long it is, in ticks, and its samples.
type Heard = (i64, Arc<Sound>);

/// Why a file is not there as sound.
#[derive(Clone)]
enum Silent {
    /// It is longer than these ticks, the most that was asked for, or there is no memory for its sound.
    Longer(i64),
    /// It cannot be read, for this reason.
    Unreadable(String),
}

/// An audio file as sound, at one sample rate.
struct Decoded {
    rate: u32,
    sound: Result<Heard, Silent>,
}

/// The files as they were, for [`Shelf::take_back`].
pub(crate) type Marks = BTreeMap<String, File>;

/// The audio files that are held, by the SHA-256 of their bytes. An undo may bring a deleted recording
/// back, so its file stays: until the song is closed when only the engine has it, and while there is room
/// when a host keeps it. Its sound stays while a recording names it.
pub(crate) struct Shelf {
    files: BTreeMap<String, File>,
    /// How many files arrived.
    arrived: u64,
    /// The most bytes a file has that is added. One the song names is taken however large it is.
    most: u64,
    decoded: Mutex<BTreeMap<String, Decoded>>,
}

/// The files the recordings of a song name.
fn named_files(model: &SongModel) -> BTreeSet<&str> {
    model.recordings.iter().filter_map(|recording| recording.asset.hash()).collect()
}

/// Whether a file that sounds for `long` ticks is the one that `recording` names, by its length.
fn is_as_long(long: i64, recording: &Recording) -> bool {
    long.abs_diff(recording.duration.ticks()) <= SLACK.unsigned_abs()
}

/// The most ticks a file sounds for that is as long as `recording` says.
fn longest(recording: &Recording) -> i64 {
    recording.duration.ticks().saturating_add(SLACK)
}

/// What the sounds of the files besides `hash` leave of an hour.
fn left_beside(decoded: &BTreeMap<String, Decoded>, hash: &str) -> i64 {
    let others = decoded.iter().filter(|(own, _)| *own != hash).filter_map(|(_, kept)| kept.sound.as_ref().ok());
    MAX_RECORDED - others.map(|(long, _)| long).sum::<i64>()
}

impl Shelf {
    /// The files that came with the file of the song `model`, however large they are. `most` is for those
    /// that are added.
    pub(crate) fn of(model: &SongModel, assets: Assets, most: u64) -> Shelf {
        let mut shelf = Shelf { files: BTreeMap::new(), arrived: 0, most, decoded: Mutex::default() };
        let named = named_files(model);
        for (hash, bytes) in assets {
            shelf.put(&hash, &bytes, true, named.contains(hash.as_str()));
        }
        shelf
    }

    /// The song was read again from its file, whose shelf is `fresh`, and is now `model`: takes in what that
    /// file carries, and lets go of what came with it before and that the song does not name any more. What a
    /// step may name stays while there is room; `steps` says whether there is one to undo or redo.
    pub(crate) fn read_again(&mut self, model: &SongModel, fresh: &Shelf, steps: bool) {
        let named = named_files(model);
        for (hash, file) in fresh.files.iter().filter(|(hash, file)| file.carried && named.contains(hash.as_str())) {
            self.put(hash, &file.bytes, true, true);
        }
        for (hash, file) in &mut self.files {
            file.named = named.contains(hash.as_str());
        }
        self.files.retain(|_, file| file.named || file.waits.is_some() || steps && file.stepped);
        self.give_way(model, true);
        self.keep(model);
    }

    /// Puts a file there; once the song's file carries it, it stays so.
    fn put(&mut self, hash: &str, bytes: &Arc<Vec<u8>>, carried: bool, named: bool) {
        self.arrived += 1;
        let file = File { bytes: bytes.clone(), carried, arrived: self.arrived, waits: None, named, stepped: false };
        self.files.entry(hash.to_owned()).or_insert(file).carried |= carried;
    }

    /// The files the song's file is to carry.
    pub(crate) fn carried(&self) -> Assets {
        self.files.iter().filter(|(_, file)| file.carried).map(|(hash, file)| (hash.clone(), file.bytes.clone())).collect()
    }

    fn bytes(&self, reference: &str) -> Option<&Arc<Vec<u8>>> {
        self.files.get(asset_hash_of(reference)?).map(|file| &file.bytes)
    }

    /// The file `hash` as sound at `rate`, decoded when it is first asked for; `None` when it is not there.
    /// One that is longer than `most` ticks, or than what the sounds of the other files leave of an hour, is
    /// refused: whatever a song says of its files, no more is decoded than there is room for.
    fn sound(&self, hash: &str, rate: u32, most: i64) -> Option<Result<Heard, Silent>> {
        let file = self.files.get(hash)?;
        let mut decoded = self.decoded.lock().unwrap_or_else(PoisonError::into_inner);
        if file.named && left_beside(&decoded, hash) < most {
            // The song comes before what waits to be added to it, which is decoded again when it is.
            decoded.retain(|own, _| self.files.get(own).is_none_or(|file| file.waits.is_none()));
        }
        let most = most.min(left_beside(&decoded, hash));
        match decoded.get(hash).filter(|kept| kept.rate == rate).map(|kept| &kept.sound) {
            // There was less room for it then.
            Some(Err(Silent::Longer(tried))) if *tried < most => {}
            Some(sound) => return Some(sound.clone()),
            None => {}
        }
        // Not two of them at a time: each may take hundreds of megabytes.
        decoded.remove(hash);
        let sound = if most < 1 { Err(Silent::Longer(0)) } else { decode(&file.bytes, rate, most) };
        decoded.insert(hash.to_owned(), Decoded { rate, sound: sound.clone() });
        Some(sound)
    }

    /// The sound of a recording: of the file it names, when that is as long as the recording says.
    fn sound_of(&self, recording: &Recording, rate: u32) -> Option<Arc<Sound>> {
        let (long, sound) = self.sound(recording.asset.hash()?, rate, longest(recording))?.ok()?;
        is_as_long(long, recording).then_some(sound)
    }

    /// Whether a recording's file is there and, as far as is known, is the one it names and can be played.
    pub(crate) fn holds(&self, recording: &Recording) -> bool {
        let Some(hash) = recording.asset.hash().filter(|hash| self.files.contains_key(*hash)) else { return false };
        let decoded = self.decoded.lock().unwrap_or_else(PoisonError::into_inner);
        match decoded.get(hash).map(|kept| &kept.sound) {
            None => true,
            Some(Ok((long, _))) => is_as_long(*long, recording),
            // It is longer than another recording of it says, which tells nothing of this one while there is room.
            Some(Err(Silent::Longer(tried))) => *tried < longest(recording) && longest(recording) <= left_beside(&decoded, hash),
            Some(Err(Silent::Unreadable(_))) => false,
        }
    }

    /// Forgets a file.
    pub(crate) fn drop_file(&mut self, hash: &str) {
        self.files.remove(hash);
        self.decoded.get_mut().unwrap_or_else(PoisonError::into_inner).remove(hash);
    }

    /// How many samples there are to decode before a recording is heard.
    fn waiting(&self, recording: &Recording, rate: u32) -> u64 {
        let decoded = self.decoded.lock().unwrap_or_else(PoisonError::into_inner);
        let ready = |hash: &str| !self.files.contains_key(hash) || decoded.get(hash).is_some_and(|kept| kept.rate == rate);
        if recording.asset.hash().is_none_or(ready) { 0 } else { crate::sound::sample_at(recording.duration.ticks(), rate) }
    }

    /// The song is `model` after a step. Lets go of the sound of files that no recording of it names any
    /// more, or at another rate. One that waits for a recording keeps its own.
    pub(crate) fn keep(&mut self, model: &SongModel) {
        let named = named_files(model);
        for (hash, file) in &mut self.files {
            let is_named = named.contains(hash.as_str());
            file.stepped |= file.named != is_named;
            file.named = is_named;
            file.waits = file.waits.filter(|_| !is_named);
        }
        let files = &self.files;
        let waits = |hash: &str| files.get(hash).and_then(|file| file.waits).is_some_and(|waits| !waits.passed);
        let decoded = self.decoded.get_mut().unwrap_or_else(PoisonError::into_inner);
        decoded.retain(|hash, kept| kept.rate == model.sample_rate && (named.contains(hash.as_str()) || waits(hash)));
    }

    /// Which of the files a command names wait for it: they are not kept when it is refused.
    pub(crate) fn waiting_for(&self, command: &str, params: &Value) -> Vec<String> {
        let mut named = named_by(command, params);
        named.retain(|hash| self.files.get(hash).is_some_and(|file| file.waits.is_some()));
        named
    }

    /// An edit was made: the files that wait on lose their sound, and give way to the next that need room.
    pub(crate) fn pass_over(&mut self) {
        let decoded = self.decoded.get_mut().unwrap_or_else(PoisonError::into_inner);
        for (hash, file) in &mut self.files {
            if let Some(waits) = &mut file.waits {
                waits.passed = true;
                decoded.remove(hash);
            }
        }
    }

    /// How long the recordings of the song and the files beside them are that wait or are held as sound,
    /// in ticks, the file `but` left out, and those an edit has passed over unless `passed`.
    fn length(&self, model: &SongModel, but: &str, passed: bool) -> i64 {
        let named = named_files(model);
        let decoded = self.decoded.lock().unwrap_or_else(PoisonError::into_inner);
        let beside = self.files.iter().filter(|(hash, _)| *hash != but && !named.contains(hash.as_str()));
        let beside = beside.filter(|(_, file)| passed || !file.waits.is_some_and(|waits| waits.passed));
        let long = beside.filter_map(|(hash, file)| {
            let sound = decoded.get(hash).and_then(|kept| kept.sound.as_ref().ok()).map(|(long, _)| *long);
            file.waits.map_or(sound, |waits| waits.duration)
        });
        recorded(model) + long.sum::<i64>()
    }

    /// How many bytes the files have together that are held or that the song names, the file `but` left
    /// out. One that is not here counts with the size the song says.
    fn size(&self, model: &SongModel, but: &str) -> u64 {
        let away = model.recordings.iter().filter_map(|recording| Some((recording.asset.hash()?, recording.asset.size?)));
        let away: BTreeMap<&str, u64> = away.filter(|(hash, _)| *hash != but && !self.files.contains_key(*hash)).collect();
        let held = self.files.iter().filter(|(hash, file)| *hash != but && !file.is_staged()).map(|(_, file)| file.bytes.len() as u64);
        held.chain(away.into_values()).fold(0, u64::saturating_add)
    }

    /// Whether there is room for the file `hash` of `size` bytes in the 1 GB there is for all of them, when
    /// files go that nothing names and that a host has. One the song names already is always taken: the
    /// song cannot do without it, and another cannot be told from it.
    fn check_room(&self, model: &SongModel, hash: &str, size: u64) -> Result<(), String> {
        let named = named_files(model);
        if named.contains(hash) {
            return Ok(());
        }
        check_size(size, self.most)?;
        let beside = || self.files.iter().filter(|(own, _)| *own != hash && !named.contains(own.as_str())).map(|(_, file)| file);
        let bytes = |files: &mut dyn Iterator<Item = &File>| files.map(|file| file.bytes.len() as u64).sum::<u64>();
        let all = self.size(model, hash).saturating_add(size);
        let short = all.saturating_sub(MAX_FILES).saturating_sub(bytes(&mut beside().filter(|file| file.is_free())));
        if short > 0 {
            // Deleted ones that only the engine has: a save leaves them out.
            let deleted = bytes(&mut beside().filter(|file| file.carried));
            check_sizes(all, if deleted < short { 0 } else { deleted })?;
        }
        Ok(())
    }

    /// Lets go of files that nothing names, the oldest first, while all of them have more than 1 GB, and of
    /// those that an edit has passed over while they come to more than an hour with the song's recordings.
    /// Those that only the engine has go only when `all` do, and last: nobody can bring them again.
    fn give_way(&mut self, model: &SongModel, all: bool) {
        let named = named_files(model);
        let mut bytes = self.size(model, "").saturating_sub(MAX_FILES);
        let mut ticks = self.length(model, "", true) - MAX_RECORDED;
        let beside = self.files.iter().filter(|(hash, file)| !named.contains(hash.as_str()) && (all || !file.carried));
        let mut beside: Vec<(bool, u64, String)> = beside.map(|(hash, file)| (file.carried, file.arrived, hash.clone())).collect();
        beside.sort_unstable();
        for (_, _, hash) in beside {
            let Some(file) = self.files.get(&hash) else { continue };
            let passed = file.waits.filter(|waits| waits.passed).and_then(|waits| waits.duration).unwrap_or(0);
            let (size, is_free) = (file.bytes.len() as u64, file.is_free() || all && file.waits.is_none());
            if bytes > 0 && is_free || ticks > 0 && passed > 0 {
                bytes = bytes.saturating_sub(size);
                ticks -= passed;
                self.drop_file(&hash);
            }
        }
    }

    /// How long the file `hash` may be, which the song does not name: what an hour leaves when the files go
    /// that an edit has passed over.
    fn room(&self, model: &SongModel, hash: &str) -> i64 {
        (MAX_RECORDED - self.length(model, hash, false)).min(MAX_RECORDING)
    }

    /// The files as they are, for [`Self::take_back`].
    pub(crate) fn marks(&self) -> Marks {
        self.files.clone()
    }

    /// Goes back to `marks`: files that came since are forgotten, those that went are there again, and the
    /// others are what they were.
    pub(crate) fn take_back(&mut self, marks: Marks) {
        self.files = marks;
        let files = &self.files;
        self.decoded.get_mut().unwrap_or_else(PoisonError::into_inner).retain(|hash, _| files.contains_key(hash));
    }
}

/// The hashes of the files a command names as the host keeps them.
fn named_by(command: &str, params: &Value) -> Vec<String> {
    let one = |params: &Value| Some(asset_hash_of(params.get("asset")?.get("asset")?.as_str()?)?.to_owned());
    match command {
        "recording.add" => one(params).into_iter().collect(),
        "edit.steps" => params.get("steps").and_then(Value::as_array).into_iter().flatten().filter_map(|step| one(step.get("params")?)).collect(),
        _ => Vec::new(),
    }
}

/// An audio file as sound at `rate`, refused when it is longer than `most` ticks.
fn decode(bytes: &Arc<Vec<u8>>, rate: u32, most: i64) -> Result<Heard, Silent> {
    let pcm = decode_within(bytes, seconds(most)).map_err(|error| match error {
        // It says so as well when there is no memory for the sound of a file, as of a long one at 192 kHz.
        MediaError::TooLong => Silent::Longer(most),
        MediaError::Corrupt(why) => Silent::Unreadable(format!(
            "unsupported-format: the audio file is damaged ({why}): save it again with the program it comes from, or take another copy of it"
        )),
        error => Silent::Unreadable(format!("unsupported-format: the audio file cannot be read: {error}")),
    })?;
    let channels = usize::from(pcm.channels).max(1);
    let frames = (pcm.samples.len() / channels) as u64;
    let long = crate::sound::ticks_of(frames, pcm.rate);
    check_length(long).map_err(|error| Silent::Unreadable(error.to_string()))?;
    let sound = Sound::of(&pcm.samples, channels, pcm.rate, rate).ok_or_else(|| {
        Silent::Unreadable(format!("unsupported-format: there is no way to play {} samples a second, or not the memory for them", pcm.rate))
    })?;
    Ok((long, Arc::new(sound)))
}

fn seconds(ticks: i64) -> f64 {
    ticks as f64 / TICKS_PER_SECOND as f64
}

/// The refusal of a file that is longer than the `most` ticks it may have.
fn too_long(most: i64) -> String {
    if most < MAX_RECORDING {
        return no_room(MAX_RECORDED - most).into();
    }
    invalid("the audio file is longer than 30 minutes, or too long to be read at its sample rate: cut it into shorter files")
}

/// The refusal of a file that `recording` names, and that sounds for `is` instead of what the recording says.
fn another(recording: &Recording, is: &str) -> String {
    invalid(format!(
        "the recording {:?} ({}) says that its audio file sounds for {:.2} seconds, and this one sounds for {is}, so it is not the file it names: delete that recording to add this file as a new one",
        recording.name,
        named(types::RECORDING, &recording.id),
        seconds(recording.duration.ticks())
    ))
}

/// The media type of an audio file, by what is in it.
fn type_of(bytes: &[u8]) -> &'static str {
    match Container::sniff(bytes) {
        Container::Wav => "audio/wav",
        Container::Aiff => "audio/aiff",
        Container::Caf => "audio/x-caf",
        Container::Flac => "audio/flac",
        Container::Mp3 => "audio/mpeg",
        Container::Adts => "audio/aac",
        Container::Ogg => "audio/ogg",
        Container::Mp4 => "audio/mp4",
        Container::Matroska => "audio/webm",
        Container::Asf | Container::Unknown => "application/octet-stream",
    }
}

/// The hash in `reference`, refused when `bytes` are those of another file.
fn hash_of<'a>(reference: &'a str, bytes: &[u8]) -> Result<&'a str, String> {
    let hash = asset_hash_of(reference)
        .ok_or_else(|| invalid(format!("{reference:?} names no file the host keeps, which is `kition-asset:` and 64 digits and letters")))?;
    let own = sha256_hex(bytes);
    if own != hash {
        return Err(invalid(format!("the bytes are not those of {reference}: they are those of {}", asset_ref(&own))));
    }
    Ok(hash)
}

/// A file as a page is told of it.
fn told(asset: &AssetRef) -> Value {
    let mut told = json!({ "ref": asset.asset, "mime": asset.mime });
    if let (Some(name), Some(told)) = (&asset.name, told.as_object_mut()) {
        told.insert("name".into(), json!(name));
    }
    told
}

fn unavailable(message: impl std::fmt::Display) -> String {
    format!("unavailable: {message}")
}

fn bytes_of(samples: impl Iterator<Item = f32>) -> Vec<u8> {
    samples.flat_map(f32::to_le_bytes).collect()
}

impl MusicDocument {
    /// The audio file `recording.add {path | data, mimeType | asset}` is given, and its bytes when the host does not
    /// keep them. It is not read when it and `beside`, the bytes that were read for the same command, are too many.
    fn file_of(&self, params: &Value, beside: u64) -> Result<(AssetRef, Option<Vec<u8>>), String> {
        let given = |key: &str| params.get(key).filter(|value| !value.is_null());
        let text = |key: &str| given(key).map(|value| value.as_str().ok_or_else(|| invalid(format!("`{key}` must be a string")))).transpose();
        let mime = text("mimeType")?;
        if mime.is_some() && given("data").is_none() {
            return Err(invalid("`mimeType` goes with `data`"));
        }
        // One that is too large to be added is read only when it may be one the song has already.
        let fits = |size: u64| -> Result<(), String> {
            if !self.model().recordings.iter().any(|recording| recording.asset.size.is_none_or(|own| own == size)) {
                check_size(size, self.shelf.most)?;
            }
            if beside > 0 {
                check_sizes(beside.saturating_add(size), 0)?;
            }
            Ok(())
        };
        Ok(match (text("path")?, text("data")?, given("asset")) {
            (Some(path), None, None) => {
                fits(kition_kit::host::size(path)?)?;
                let bytes = kition_kit::host::read(path)?;
                let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
                (AssetRef::of_bytes(&bytes, type_of(&bytes)).with_name(file), Some(bytes))
            }
            (None, Some(data), None) => {
                let filled = data.bytes().rev().take_while(|end| *end == b'=').count();
                fits((data.len() / 4 * 3).saturating_sub(filled) as u64)?;
                let bytes = STANDARD.decode(data).map_err(|error| invalid(format!("`data` is not base64: {error}")))?;
                (AssetRef::of_bytes(&bytes, mime.filter(|mime| !mime.trim().is_empty()).unwrap_or(type_of(&bytes))), Some(bytes))
            }
            (None, None, Some(asset)) => {
                let wrong = || invalid("`asset` is what the host answered for the file it keeps: { asset: \"kition-asset:…\", mime, name?, size? }");
                let known = ["asset", "mime", "name", "size"];
                if let Some(other) = asset.as_object().and_then(|asset| asset.keys().find(|key| !known.contains(&key.as_str()))) {
                    return Err(invalid(format!("`asset.{other}` is not known here: {} are", known.join(", "))));
                }
                let asset: AssetRef = serde_json::from_value(asset.clone()).ok().filter(AssetRef::is_valid).ok_or_else(wrong)?;
                let held = self.shelf.bytes(&asset.asset).map(|bytes| bytes.len() as u64);
                let size = held.ok_or_else(|| unavailable("the bytes of `asset` are not here yet: give the file as `path` or as `data`"))?;
                (asset.with_size(size), None)
            }
            _ => return Err(invalid("give the audio file as one of `path`, `data` and `asset`")),
        })
    }

    /// Reads the audio file `recording.add` would add, for a page to have its host keep it: its bytes, then `{ref,
    /// mime, name?}` as JSON, then how many bytes that has, in four, the lowest first. `beside` is how many bytes
    /// were read before for the same command. Nothing is held, and whether the song has room is for the command to say.
    pub fn read_recording(&self, params: &Value, beside: u64) -> Result<Vec<u8>, String> {
        let (asset, bytes) = self.file_of(params, beside)?;
        let bytes = Arc::new(bytes.unwrap_or_else(|| self.asset_bytes(&asset.asset)));
        // Its start tells whether it is a sound at all: a host need not keep one that is none.
        if let Err(Silent::Unreadable(why)) = decode(&bytes, self.model().sample_rate, 0) {
            return Err(why);
        }
        let mut read = Arc::unwrap_or_clone(bytes);
        let told = told(&asset).to_string();
        read.extend(told.as_bytes());
        read.extend(u32::try_from(told.len()).unwrap_or_default().to_le_bytes());
        Ok(read)
    }

    /// `recording.add {name, path | data, mimeType | asset}`.
    pub(crate) fn add_recording(&mut self, params: &Value, origin: &Origin) -> Result<Value, String> {
        let (asset, bytes) = self.file_of(params, 0)?;
        let hash = asset.hash().unwrap_or_default().to_owned();
        let is_new = !self.shelf.files.contains_key(&hash);
        let model = self.session.model();
        self.shelf.check_room(model, &hash, asset.size.unwrap_or_default())?;
        let most = self.shelf.room(model, &hash);
        if let Some(bytes) = bytes {
            self.shelf.put(&hash, &Arc::new(bytes), false, named_files(model).contains(hash.as_str()));
        }
        let added = self.length_of(&hash, most).and_then(|duration| {
            Ok(self.session.execute(origin, |model, tx| add(&mut Edit { model, tx }, Params::new(params)?, &asset, duration))?)
        });
        if added.is_err() && is_new {
            self.shelf.drop_file(&hash);
        }
        let (answer, damage) = added?;
        self.shelf.give_way(self.session.model(), false);
        self.changed(&damage);
        // Only the host's own reference says that a host keeps the bytes; the song's file carries any other.
        let kept = params.get("asset").is_some_and(|asset| !asset.is_null());
        let carried = !kept && self.shelf.files.get_mut(&hash).is_some_and(|file| !std::mem::replace(&mut file.carried, true));
        if carried && answer.get("added") == Some(&json!(false)) {
            // The song had the recording and lacked its file, or its file did: there is something to save.
            self.revision += 1;
            self.brought.back += 1;
        }
        Ok(answer)
    }

    /// How long the file `hash` sounds, refused when it is longer than `most` ticks, and, when recordings of
    /// the song name it, when it is of another length than they say.
    fn length_of(&self, hash: &str, most: i64) -> Result<i64, String> {
        let model = self.model();
        let naming = || model.recordings.iter().filter(|recording| recording.asset.hash() == Some(hash));
        let says = naming().max_by_key(|recording| recording.duration.ticks());
        let most = says.map_or(most, longest);
        let sound = self.shelf.sound(hash, model.sample_rate, most).ok_or_else(|| unavailable("the audio file is not here"))?;
        match (sound, says) {
            (Ok((long, _)), Some(recording)) if !naming().any(|recording| is_as_long(long, recording)) => {
                Err(another(recording, &format!("{:.2}", seconds(long))))
            }
            (Ok((long, _)), _) => Ok(long),
            (Err(Silent::Longer(tried)), Some(recording)) if tried >= most => Err(another(recording, "longer")),
            (Err(Silent::Longer(tried)), _) => Err(too_long(tried)),
            (Err(Silent::Unreadable(why)), _) => Err(why),
        }
    }

    /// Says of the recordings in the song's structure which are not there.
    pub(crate) fn mark_missing(&self, song: &mut Value) {
        let told = song.get_mut("recordings").and_then(Value::as_array_mut);
        for (told, recording) in told.into_iter().flatten().zip(&self.model().recordings) {
            if let Some(told) = told.as_object_mut().filter(|_| !self.shelf.holds(recording)) {
                told.insert("missing".into(), json!(true));
            }
        }
    }

    /// The recordings the score of the song names, each once.
    fn played(&self) -> Vec<&Recording> {
        let model = self.model();
        let mut seen = BTreeSet::new();
        let all = model.tracks.iter().flat_map(|track| played_by(model, track));
        all.filter(|recording| seen.insert(&recording.id)).collect()
    }

    /// The sounds the score of the song plays, by their keys in it. One that is not there is left out, and
    /// is silent.
    pub(crate) fn sounds(&self) -> Sounds {
        let rate = self.model().sample_rate;
        let sound = |recording: &Recording| Some((sound_key(recording, rate), self.shelf.sound_of(recording, rate)?));
        let instrument = |kind: &str| Some((instrument_key(kind, rate), instruments::sound(kind, rate)?.ok()?));
        let recordings = self.played().into_iter().filter_map(sound);
        recordings.chain(self.instruments().into_iter().filter_map(instrument)).collect()
    }

    /// The instruments of the song that play recordings of their own, each once, by their kind.
    fn instruments(&self) -> BTreeSet<&str> {
        let kinds = self.model().tracks.iter().filter_map(|track| Some(track.instrument.as_ref()?.kind.as_str()));
        kinds.filter(|kind| is_recorded(kind)).collect()
    }

    /// Which of them have no recordings here, so that they are silent: the page has them, and gives them
    /// ([`give_instrument`](crate::give_instrument)).
    pub fn missing_instruments(&self) -> Value {
        self.instruments().into_iter().filter(|kind| !instruments::has(kind)).collect()
    }

    /// The page gave the recordings of an instrument: the same song sounds different now.
    pub fn heard_anew(&mut self) {
        *self.listened.get_mut().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// [`Self::sounds`] for a file or a measurement, which are of the whole song: refused while a
    /// recording that is heard is not there.
    pub(crate) fn all_sounds(&self) -> Result<Sounds, String> {
        let sounds = self.sounds();
        let model = self.model();
        for kind in self.instruments() {
            if !sounds.contains_key(&instrument_key(kind, model.sample_rate)) {
                let why = instruments::sound(kind, model.sample_rate).and_then(Result::err);
                return Err(
                    why.unwrap_or_else(|| unavailable(format!("the recordings of the instrument {kind} are not here yet: try again in a moment")))
                );
            }
        }
        match heard_of(model).find(|recording| !sounds.contains_key(&sound_key(recording, model.sample_rate))) {
            None => Ok(sounds),
            Some(lost) => Err(unavailable(format!(
                "the audio file of the recording {:?} ({}) is not there, or is not the one it names, so the song cannot be heard as it is: add the same file again with recording.add, or mute what plays it",
                lost.name,
                named(types::RECORDING, &lost.id)
            ))),
        }
    }

    /// How many samples are still to be decoded: of the recordings the song plays, and of its instruments' own.
    pub(crate) fn to_decode(&self) -> (u64, u64) {
        let rate = self.model().sample_rate;
        let recordings = self.played().into_iter().map(|recording| self.shelf.waiting(recording, rate)).sum();
        (recordings, self.instruments().into_iter().map(|kind| instruments::waiting(kind, rate)).sum())
    }

    /// What the tracks of recordings are called that are heard: a file of notes has none of them.
    pub(crate) fn heard_recordings(&self) -> Vec<&str> {
        let model = self.model();
        let heard = play::heard_at_all(model);
        let audio = model.tracks.iter().filter(|track| track.kind == TrackKind::Audio && heard.get(&track.id) == Some(&true));
        audio.filter(|track| played_by(model, track).next().is_some()).map(|track| track.name.as_str()).collect()
    }

    /// The files of the song's recordings that are here: `[{ref, mime, name?}]`, for a page to have its
    /// host keep them.
    pub fn held_assets(&self) -> Value {
        let mut seen = BTreeSet::new();
        let held = self.model().recordings.iter().map(|recording| &recording.asset);
        let held = held.filter(|asset| self.shelf.bytes(&asset.asset).is_some() && seen.insert(&asset.asset));
        held.map(told).collect()
    }

    /// The bytes of a file, by its reference; empty when it is not here.
    pub fn asset_bytes(&self, reference: &str) -> Vec<u8> {
        self.shelf.bytes(reference).map(|bytes| bytes.to_vec()).unwrap_or_default()
    }

    /// The references of the files the song's recordings name and that are not here.
    pub fn missing_assets(&self) -> Value {
        let named: BTreeSet<&str> = self.model().recordings.iter().map(|recording| recording.asset.asset.as_str()).collect();
        named.into_iter().filter(|reference| self.shelf.bytes(reference).is_none()).collect()
    }

    /// Takes the bytes of a file the host keeps, whether or not the song names it yet: how long it
    /// sounds, in ticks. Refused when they are not the bytes the reference names, or are no sound.
    pub fn give_asset(&mut self, reference: &str, bytes: Vec<u8>) -> Result<i64, String> {
        let hash = hash_of(reference, &bytes)?;
        let known = self.shelf.files.contains_key(hash);
        let model = self.session.model();
        let is_named = named_files(model).contains(hash);
        self.shelf.check_room(model, hash, bytes.len() as u64)?;
        // What one the song names sounds for is counted already.
        let most = if is_named { MAX_RECORDING } else { self.shelf.room(model, hash) };
        if most < 1 {
            return Err(too_long(most));
        }
        self.shelf.put(hash, &Arc::new(bytes), false, is_named);
        let answer = self.length_of(hash, most);
        if let Some(file) = self.shelf.files.get_mut(hash).filter(|file| !is_named && (!known || file.waits.is_some())) {
            // One the song names stays when it cannot be played, so nobody fetches it again to the same end.
            match &answer {
                Ok(duration) => file.waits = Some(Waits { duration: Some(*duration), passed: false }),
                Err(_) => self.shelf.drop_file(hash),
            }
        }
        self.shelf.give_way(self.session.model(), false);
        if is_named && !known {
            // The same song sounds different now.
            *self.listened.get_mut().unwrap_or_else(PoisonError::into_inner) = None;
        }
        answer
    }

    /// Takes the bytes of a file the host keeps for a command that is about to name it. No room is kept for it: the
    /// command says whether there is any, and whether it is a sound, when its turn comes among the steps.
    pub fn stage_asset(&mut self, reference: &str, bytes: Vec<u8>) -> Result<(), String> {
        let hash = hash_of(reference, &bytes)?;
        if named_files(self.model()).contains(hash) {
            return self.give_asset(reference, bytes).map(drop);
        }
        self.shelf.put(hash, &Arc::new(bytes), false, false);
        // One that is here already for a person's import, or that only the engine has, stays what it is.
        if let Some(file) = self.shelf.files.get_mut(hash).filter(|file| !file.carried && file.waits.is_none_or(|waits| waits.duration.is_none())) {
            file.waits = Some(Waits { duration: None, passed: false });
        }
        Ok(())
    }

    /// The command that a file was staged for does not run: lets go of it.
    pub fn release_asset(&mut self, reference: &str) {
        let Some(hash) = asset_hash_of(reference) else { return };
        if self.shelf.files.get(hash).is_some_and(File::is_staged) {
            self.shelf.drop_file(hash);
        }
    }

    /// The sounds [`MusicDocument::play_plan`] names that are here: `[{key: [low, high], recording,
    /// frames}]`, the key in two halves of 32 bits. The recordings of an instrument have `instrument`, its
    /// kind, in place of `recording`, and `zones`: eight numbers for each of them, as the player takes them.
    pub fn play_sounds(&self) -> Value {
        let rate = self.model().sample_rate;
        let mut seen = BTreeSet::new();
        let one = |recording: &Recording| {
            let key = sound_key(recording, rate);
            let sound = self.shelf.sound_of(recording, rate).filter(|_| seen.insert(key))?;
            Some(json!({ "key": [key as u32, (key >> 32) as u32], "recording": typed(types::RECORDING, &recording.id), "frames": sound.frames() }))
        };
        let halves = |key: u64| [key as u32, (key >> 32) as u32];
        let instrument = |kind: &str| {
            let sound = instruments::sound(kind, rate)?.ok()?;
            let zones: Vec<f64> = sound.zones.iter().flat_map(instruments::numbers).collect();
            Some(json!({ "key": halves(instrument_key(kind, rate)), "instrument": kind, "frames": sound.frames(), "zones": zones }))
        };
        let recordings: Vec<Value> = self.played().into_iter().filter_map(one).collect();
        recordings.into_iter().chain(self.instruments().into_iter().filter_map(instrument)).collect()
    }

    /// The sound of a recording of the song, or of an instrument, by its kind.
    fn sound_named(&self, recording: &str) -> Result<Arc<Sound>, String> {
        let model = self.model();
        if is_recorded(recording) {
            let missing = || unavailable(format!("the recordings of the instrument {recording} are not here"));
            return instruments::sound(recording, model.sample_rate).ok_or_else(missing)?;
        }
        let found = model.recording(&object(recording)).ok_or_else(|| format!("not-found: there is no recording {recording}"))?;
        let missing = || unavailable(format!("the audio file of the recording {:?} is not there, or is not the one it names", found.name));
        self.shelf.sound_of(found, model.sample_rate).ok_or_else(missing)
    }

    /// A piece of the sound of a recording, or of an instrument's recordings, at the song's sample rate, at most `frames` samples a side from the
    /// one `from` on: those of the left, then those of the right, each four bytes, the lowest first.
    pub fn sound_part(&self, recording: &str, from: usize, frames: usize) -> Result<Vec<u8>, String> {
        let sound = self.sound_named(recording)?;
        let side = |samples: &[f32]| bytes_of(samples.iter().skip(from).take(frames).copied());
        Ok([side(&sound.left), side(&sound.right)].concat())
    }

    /// The shape of a recording's sound: the lowest and the highest sample of both sides, for each 256
    /// samples at the song's rate; each four bytes, the lowest first.
    pub fn sound_peaks(&self, recording: &str) -> Result<Vec<u8>, String> {
        let sound = self.sound_named(recording)?;
        let stretches = sound.left.chunks(STRETCH).zip(sound.right.chunks(STRETCH));
        Ok(bytes_of(stretches.flat_map(|(left, right)| {
            let both = || left.iter().chain(right).copied();
            [both().fold(f32::INFINITY, f32::min), both().fold(f32::NEG_INFINITY, f32::max)]
        })))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]
mod tests {
    use kition_kit::KitDocument;

    use super::*;

    /// A second and a half of sound, another file for each `level`.
    fn file(level: i16) -> Vec<u8> {
        let data = level.to_le_bytes().repeat(12_000);
        let mut file = b"RIFF".to_vec();
        file.extend((36 + data.len() as u32).to_le_bytes());
        file.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        file.extend(8_000_u32.to_le_bytes());
        file.extend(16_000_u32.to_le_bytes());
        file.extend(b"\x02\0\x10\0data");
        file.extend((data.len() as u32).to_le_bytes());
        file.extend(data);
        file
    }

    fn new() -> MusicDocument {
        MusicDocument::create("Tune.kmusic", 0, 0).unwrap()
    }

    fn reference(bytes: &[u8]) -> String {
        asset_ref(&sha256_hex(bytes))
    }

    /// How many files are held, and how many of them as sound.
    fn held(doc: &MusicDocument) -> (usize, usize) {
        (doc.shelf.files.len(), doc.shelf.decoded.lock().unwrap().len())
    }

    #[test]
    fn the_sound_of_a_deleted_recording_is_let_go() {
        let mut doc = new();
        let id = doc.execute("recording.add", json!({ "name": "Voice", "data": STANDARD.encode(file(1)) })).unwrap()["id"].clone();
        doc.execute("song.rename", json!({ "name": "Other" })).unwrap();
        assert_eq!(held(&doc), (1, 1));
        doc.execute("edit.delete", json!({ "ids": [id] })).unwrap();
        assert_eq!(held(&doc), (1, 0), "its file stays, for an undo");
        doc.execute("edit.undo", json!({})).unwrap();
        assert!(doc.sound_peaks(id.as_str().unwrap()).is_ok());
    }

    /// Hands a file over, as a page does.
    fn give(doc: &mut MusicDocument, level: i16) -> Result<i64, String> {
        let bytes = file(level);
        doc.give_asset(&reference(&bytes), bytes)
    }

    /// The step that names a file that was handed over.
    fn names(level: i16) -> Value {
        json!({ "command": "recording.add", "params": { "name": "Voice", "asset": { "asset": reference(&file(level)), "mime": "audio/wav" } } })
    }

    #[test]
    fn a_file_handed_over_waits_for_the_step_that_names_it() {
        let mut doc = new();
        give(&mut doc, 1).unwrap();
        give(&mut doc, 2).unwrap();
        assert_eq!(held(&doc), (2, 2));
        // A person goes on working while files are read.
        doc.execute("song.rename", json!({ "name": "Other" })).unwrap();
        assert_eq!(held(&doc), (2, 0));
        doc.execute("edit.steps", json!({ "steps": [names(1), names(2)] })).unwrap();
        assert_eq!(held(&doc), (2, 2));
        // A step that is refused leaves nothing of what it was to bring, by either way.
        let wrong = json!({ "command": "clip.add", "params": { "track": "track:gone", "recording": "$0", "start": 0 } });
        give(&mut doc, 3).unwrap();
        doc.execute("edit.steps", json!({ "steps": [names(3), wrong] })).unwrap_err();
        assert_eq!(held(&doc), (2, 2));
        let whole = json!({ "command": "recording.add", "params": { "name": "Voice", "data": STANDARD.encode(file(4)) } });
        doc.execute("edit.steps", json!({ "steps": [whole, wrong] })).unwrap_err();
        assert_eq!(held(&doc), (2, 2));
    }

    #[test]
    fn files_that_wait_count_toward_the_hour() {
        let mut doc = new();
        let long = AssetRef::of_bytes(b"half an hour", "audio/wav");
        let params = json!({ "name": "Long" });
        doc.session
            .execute(&Origin::person("person:local"), |model, tx| add(&mut Edit { model, tx }, Params::new(&params)?, &long, MAX_RECORDING))
            .unwrap();
        give(&mut doc, 1).unwrap();
        // As if it sounded for all but a second of the other half hour.
        let hash = sha256_hex(&file(1));
        doc.shelf.files.get_mut(&hash).unwrap().waits.as_mut().unwrap().duration = Some(MAX_RECORDING - TICKS_PER_SECOND);
        let error = give(&mut doc, 2).unwrap_err();
        assert!(error.starts_with("invalid-params") && error.contains("59:59 long") && error.contains("an hour is the most"), "{error}");
        assert_eq!(held(&doc), (1, 1), "the one that is refused is not kept");
        // An edit that does not name it was made: it gives way.
        doc.execute("song.rename", json!({ "name": "Other" })).unwrap();
        give(&mut doc, 2).unwrap();
        assert!(!doc.shelf.files.contains_key(&hash));
        assert_eq!(held(&doc), (1, 1));
    }

    /// What is decoded counts, not what a recording says of itself: a song whose recordings say too little
    /// is given no more than its hour.
    #[test]
    fn what_is_decoded_counts_toward_the_hour() {
        let mut doc = new();
        for level in 1..3 {
            doc.execute("recording.add", json!({ "name": "Voice", "data": STANDARD.encode(file(level)) })).unwrap();
        }
        let recordings = doc.model().recordings.clone();
        let rate = doc.model().sample_rate;
        let mut decoded = doc.shelf.decoded.lock().unwrap();
        decoded.clear();
        // As if another took all but a second of the hour.
        decoded.insert("other".into(), Decoded { rate, sound: Ok((MAX_RECORDED - TICKS_PER_SECOND, Arc::new(Sound::default()))) });
        drop(decoded);
        assert!(doc.shelf.sound_of(&recordings[0], rate).is_none(), "a second and a half are too much");
        assert!(!doc.shelf.holds(&recordings[0]) && doc.shelf.holds(&recordings[1]));
        // When there is room again, it is read.
        doc.shelf.decoded.lock().unwrap().remove("other");
        assert!(doc.shelf.sound_of(&recordings[0], rate).is_some() && doc.shelf.holds(&recordings[0]));
    }

    /// The files of deleted recordings are kept for an undo. Those a host has are let go of when there is no
    /// room, from the oldest on, and an undo asks for them again; those only the engine has stay.
    #[test]
    fn files_nothing_names_give_way_from_the_oldest_on() {
        let mut doc = new();
        let hash = |level: i16| sha256_hex(&file(level));
        let add = |doc: &mut MusicDocument, level: i16, by_host: bool| {
            let mut params = names(level)["params"].clone();
            if by_host {
                give(doc, level).unwrap();
            } else {
                params = json!({ "name": "Voice", "data": STANDARD.encode(file(level)) });
            }
            doc.execute("recording.add", params).unwrap()["id"].clone()
        };
        let named = add(&mut doc, 1, true);
        let (by_host, by_data) = (add(&mut doc, 2, true), add(&mut doc, 3, false));
        doc.execute("edit.delete", json!({ "ids": [by_host] })).unwrap();
        doc.execute("edit.delete", json!({ "ids": [by_data] })).unwrap();
        // Ten more of a hundred megabytes that a host keeps, that nobody has written to.
        let large = Arc::new(vec![0; 100 << 20]);
        let name = |at: usize| format!("{at:064}");
        for at in 0..10 {
            doc.shelf.put(&name(at), &large, false, false);
        }
        let there = |doc: &MusicDocument| (0..10).filter(|at| doc.shelf.files.contains_key(&name(*at))).collect::<Vec<_>>();
        let holds = |doc: &MusicDocument, level: i16| doc.shelf.files.contains_key(&hash(level));
        let bytes = |doc: &MusicDocument| doc.shelf.files.values().map(|file| file.bytes.len() as u64).sum::<u64>();
        give(&mut doc, 4).unwrap();
        assert!(there(&doc).len() == 10 && holds(&doc, 2), "there is room for all of them");
        // The next needs more room than the oldest has.
        doc.shelf.put(&name(10), &Arc::new(vec![0; 30 << 20]), false, false);
        give(&mut doc, 5).unwrap();
        assert!(bytes(&doc) <= MAX_FILES, "{}", bytes(&doc));
        assert!(!holds(&doc, 2), "the oldest that nothing names");
        assert_eq!(there(&doc), (1..10).collect::<Vec<_>>());
        assert!([1, 3, 4, 5].iter().all(|level| holds(&doc, *level)), "what the song and an import name, and what no host has");
        // An undo hears at once what no host has, and asks for the other again.
        doc.execute("edit.undo", json!({})).unwrap();
        assert!(doc.missing_assets() == json!([]) && doc.sound_peaks(by_data.as_str().unwrap()).is_ok());
        doc.execute("edit.undo", json!({})).unwrap();
        assert_eq!(doc.missing_assets(), json!([reference(&file(2))]));
        assert!(doc.sound_peaks(by_host.as_str().unwrap()).is_err() && doc.sound_peaks(named.as_str().unwrap()).is_ok());
        give(&mut doc, 2).unwrap();
        assert!(doc.sound_peaks(by_host.as_str().unwrap()).is_ok() && bytes(&doc) <= MAX_FILES);
    }

    /// What the song names, and what no host has, takes the room: another file is refused, by either way,
    /// and nothing is let go of for it.
    #[test]
    fn a_file_there_is_no_room_for_is_refused() {
        let mut doc = new();
        give(&mut doc, 1).unwrap();
        doc.shelf.pass_over();
        // One of the song that is not here counts with the size it says.
        let away = AssetRef { size: Some(MAX_FILES - 60_000), ..AssetRef::of_bytes(b"large", "audio/wav") };
        let params = json!({ "name": "Large" });
        doc.session
            .execute(&Origin::person("person:local"), |model, tx| add(&mut Edit { model, tx }, Params::new(&params)?, &away, TICKS_PER_SECOND))
            .unwrap();
        // Each has 24,044 bytes: there is room for two, or for one when the first is let go of.
        let whole = |level: i16| json!({ "name": "Voice", "data": STANDARD.encode(file(level)) });
        doc.execute("recording.add", whole(2)).unwrap();
        let id = doc.execute("recording.add", whole(3)).unwrap()["id"].clone();
        assert_eq!(held(&doc).0, 2, "the first gave way");
        let refused = [give(&mut doc, 4).unwrap_err(), doc.execute("recording.add", whole(4)).unwrap_err()];
        assert!(refused.iter().all(|error| error.contains("1 GB together") && error.contains("FLAC")), "{refused:?}");
        doc.execute("edit.delete", json!({ "ids": [id] })).unwrap();
        let refused = [give(&mut doc, 4).unwrap_err(), doc.execute("recording.add", whole(4)).unwrap_err()];
        assert!(refused.iter().all(|error| error.contains("1 GB together") && error.contains("open it again")), "{refused:?}");
        assert_eq!(held(&doc).0, 2);
        // As it says: the song it opens again has let go of it.
        let mut doc = MusicDocument::open("Tune.kmusic", &doc.save(None).unwrap()).unwrap();
        assert_eq!(held(&doc).0, 1);
        doc.execute("recording.add", whole(4)).unwrap();
    }

    /// An audio file as a command that has the bytes of it.
    fn whole(level: i16) -> Value {
        json!({ "name": "Voice", "data": STANDARD.encode(file(level)) })
    }

    fn add_whole(doc: &mut MusicDocument, level: i16) -> Value {
        doc.execute("recording.add", whole(level)).unwrap()["id"].clone()
    }

    fn has(doc: &MusicDocument, level: i16) -> bool {
        doc.shelf.files.contains_key(&sha256_hex(&file(level)))
    }

    /// While a song is open, a save compresses the audio files the last save did not write and no others: one
    /// that did not change costs it no more than a copy, however long it sounds. The file is the same bytes as
    /// one that is written whole.
    #[test]
    fn a_save_compresses_no_recording_again() {
        /// Saves as a host does, and answers how many files that compressed.
        fn save(doc: &mut MusicDocument) -> (Vec<u8>, Option<usize>) {
            let bytes = doc.save(None).unwrap();
            doc.mark_saved();
            (bytes, doc.base.as_ref().unwrap().compressed())
        }
        /// The bytes of the same song written by one that has not saved it before.
        fn anew(bytes: &[u8]) -> Vec<u8> {
            MusicDocument::open("Tune.kmusic", bytes).unwrap().save(None).unwrap()
        }
        let mut doc = new();
        assert_eq!(save(&mut doc).1, None, "a song without audio files");
        let (one, _) = (add_whole(&mut doc, 1), add_whole(&mut doc, 2));
        assert_eq!(save(&mut doc).1, Some(2), "the first save with them");
        for name in ["Storm", "Rain"] {
            doc.execute("song.rename", json!({ "name": name })).unwrap();
            let (bytes, compressed) = save(&mut doc);
            assert_eq!(compressed, Some(0), "only the name is another");
            assert_eq!(bytes, anew(&bytes));
        }
        doc.execute("edit.delete", json!({ "ids": [one] })).unwrap();
        add_whole(&mut doc, 3);
        let (bytes, compressed) = save(&mut doc);
        assert_eq!(compressed, Some(1), "one is gone and one is new");
        assert_eq!(bytes, anew(&bytes));
        // How the files of a song that was opened are packed is not known: its first save packs them.
        let mut doc = MusicDocument::open("Tune.kmusic", &bytes).unwrap();
        assert_eq!(save(&mut doc), (bytes.clone(), Some(2)));
        assert_eq!(save(&mut doc), (bytes, Some(0)));
    }

    /// The most a file may have is for files that are added. One a song came with is kept, plays and is saved
    /// again however large it is, and the same file is taken again; tried with a most that is less than any.
    #[test]
    fn a_file_too_large_to_be_added_stays_with_its_song() {
        let mut doc = new();
        let id = add_whole(&mut doc, 1);
        let mut doc = MusicDocument::open("Tune.kmusic", &doc.save(None).unwrap()).unwrap();
        doc.shelf.most = 10_000;
        for _ in 0..2 {
            assert!(doc.missing_assets() == json!([]) && doc.sound_peaks(id.as_str().unwrap()).is_ok());
            doc.execute("song.rename", json!({ "name": "Other" })).unwrap();
            let most = doc.shelf.most;
            doc = MusicDocument::open("Tune.kmusic", &doc.save(None).unwrap()).unwrap();
            doc.shelf.most = most;
        }
        assert_eq!(doc.execute("recording.add", whole(1)).unwrap()["added"], false);
        give(&mut doc, 1).unwrap();
        for error in [doc.execute("recording.add", whole(2)).unwrap_err(), give(&mut doc, 2).unwrap_err()] {
            assert!(error.starts_with("invalid-params") && error.contains("save it as FLAC"), "{error}");
        }
        // Without its bytes it is missing, and taken however it comes.
        let hash = sha256_hex(&file(1));
        for by_host in [true, false] {
            doc.shelf.drop_file(&hash);
            assert_eq!(doc.missing_assets(), json!([reference(&file(1))]));
            if by_host {
                give(&mut doc, 1).unwrap();
            } else {
                assert_eq!(doc.execute("recording.add", whole(1)).unwrap()["added"], false);
            }
            assert!(doc.sound_peaks(id.as_str().unwrap()).is_ok());
        }
    }

    /// Another program that puts another recording into the file again and again: the open song has what the
    /// file has, and what a step of its own may bring back.
    #[test]
    fn reading_a_file_again_lets_go_of_what_it_had() {
        let bytes = new().save(None).unwrap();
        let mut there = MusicDocument::open("Tune.kmusic", &bytes).unwrap();
        let mut here = MusicDocument::open("Tune.kmusic", &bytes).unwrap();
        let mut last = Value::Null;
        let mut next = |here: &mut MusicDocument, level: i16| {
            if !last.is_null() {
                there.execute("edit.delete", json!({ "ids": [last] })).unwrap();
            }
            last = add_whole(&mut there, level);
            let fresh = MusicDocument::open("Tune.kmusic", &there.save(None).unwrap()).unwrap();
            assert!(here.reconcile_reread(&fresh).unwrap());
            assert!(has(here, level) && here.missing_assets() == json!([]));
        };
        for level in 1..5 {
            next(&mut here, level);
            assert_eq!(held(&here).0, 1, "nothing to undo: only what the song names");
        }
        here.execute("song.rename", json!({ "name": "Other" })).unwrap();
        next(&mut here, 5);
        assert_eq!(held(&here).0, 1, "a step that names no recording");
        let id = here.inspect().unwrap()["recordings"][0]["id"].clone();
        here.execute("edit.delete", json!({ "ids": [id] })).unwrap();
        next(&mut here, 6);
        next(&mut here, 7);
        assert!(has(&here, 5) && !has(&here, 6) && held(&here).0 == 2, "an undo brings the fifth back");
        here.execute("edit.undo", json!({})).unwrap();
        assert!(here.missing_assets() == json!([]) && here.sound_peaks(id.as_str().unwrap()).is_ok());
        here.execute("edit.redo", json!({})).unwrap();
        // More than there is room for: as many go as have to, first the oldest of those a host has.
        let large = Arc::new(vec![0; 200 << 20]);
        for at in 0..8 {
            here.shelf.put(&format!("{at:064}"), &large, at % 2 == 1, false);
            here.shelf.files.get_mut(&format!("{at:064}")).unwrap().stepped = true;
        }
        next(&mut here, 8);
        let there = (0..8).filter(|at| here.shelf.files.contains_key(&format!("{at:064}"))).collect::<Vec<_>>();
        assert_eq!(there, [1, 3, 5, 6, 7]);
        for at in 8..11 {
            here.shelf.put(&format!("{at:064}"), &large, true, false);
            here.shelf.files.get_mut(&format!("{at:064}")).unwrap().stepped = true;
        }
        next(&mut here, 9);
        let there = (0..11).filter(|at| here.shelf.files.contains_key(&format!("{at:064}"))).collect::<Vec<_>>();
        assert_eq!(there, [5, 7, 8, 9, 10], "1,000 MB of them, and the song's own");
        assert!(has(&here, 9) && !has(&here, 5));
    }

    /// The room there is limits what nothing names and what is new. A file the song names is taken when it
    /// comes, though others that a redo names, and that nobody else has, fill the room.
    #[test]
    fn a_file_an_undo_asks_for_is_always_taken() {
        let mut doc = new();
        give(&mut doc, 1).unwrap();
        let id = doc.execute("recording.add", names(1)["params"].clone()).unwrap()["id"].clone();
        doc.execute("edit.delete", json!({ "ids": [id] })).unwrap();
        doc.shelf.drop_file(&sha256_hex(&file(1)));
        let large = Arc::new(vec![0; 128 << 20]);
        for at in 0..8 {
            doc.shelf.put(&format!("{at:064}"), &large, true, false);
        }
        doc.execute("edit.undo", json!({})).unwrap();
        assert_eq!(doc.missing_assets(), json!([reference(&file(1))]));
        assert!(give(&mut doc, 2).unwrap_err().contains("1 GB together"));
        // Files that wait to be added have all but a second of the hour.
        let waits = "f".repeat(64);
        doc.shelf.put(&waits, &Arc::new(vec![0; 10]), false, false);
        doc.shelf.files.get_mut(&waits).unwrap().waits = Some(Waits { duration: Some(MAX_RECORDED - TICKS_PER_SECOND), passed: false });
        let sound = Ok((MAX_RECORDED - TICKS_PER_SECOND, Arc::new(Sound::default())));
        doc.shelf.decoded.lock().unwrap().insert(waits.clone(), Decoded { rate: doc.model().sample_rate, sound });
        give(&mut doc, 1).unwrap();
        assert!(doc.missing_assets() == json!([]) && doc.sound_peaks(id.as_str().unwrap()).is_ok());
        assert!((0..8).all(|at| doc.shelf.files.contains_key(&format!("{at:064}"))), "nobody else has them");
        assert!(doc.shelf.files.contains_key(&waits), "it may still be added");
        // The same with the bytes in a command.
        doc.shelf.drop_file(&sha256_hex(&file(1)));
        assert_eq!(doc.execute("recording.add", whole(1)).unwrap()["added"], false);
        assert!(doc.sound_peaks(id.as_str().unwrap()).is_ok());
    }

    /// A gesture that is refused gives back the files that went to make room for it.
    #[test]
    fn a_refused_gesture_gives_back_what_it_let_go_of() {
        let mut doc = new();
        give(&mut doc, 1).unwrap();
        doc.shelf.pass_over();
        // There is room for the song's large one, which is not here, and for one of 24,044 bytes.
        let away = AssetRef { size: Some(MAX_FILES - 30_000), ..AssetRef::of_bytes(b"large", "audio/wav") };
        let params = json!({ "name": "Large" });
        doc.session
            .execute(&Origin::person("person:local"), |model, tx| add(&mut Edit { model, tx }, Params::new(&params)?, &away, TICKS_PER_SECOND))
            .unwrap();
        let steps = |last: Value| json!({ "steps": [{ "command": "recording.add", "params": whole(2) }, last] });
        doc.execute("edit.steps", steps(json!({ "command": "clip.set", "params": { "id": "clip:gone" } }))).unwrap_err();
        assert!(has(&doc, 1) && !has(&doc, 2));
        doc.execute("edit.steps", steps(json!({ "command": "song.rename", "params": { "name": "Two" } }))).unwrap();
        assert!(!has(&doc, 1) && has(&doc, 2));
    }

    /// Files of 20, 20 and 5 minutes are read for one import, and a person renames the song before the third:
    /// all are there for the step that names them. Only what a file really needs is let go of, the oldest first.
    #[test]
    fn an_edit_between_the_files_of_an_import_costs_none_of_them() {
        let long = |doc: &mut MusicDocument, level: i16, minutes: i64| {
            give(doc, level).unwrap();
            // As if it sounded that long.
            let file = doc.shelf.files.get_mut(&sha256_hex(&file(level))).unwrap();
            file.waits.as_mut().unwrap().duration = Some(minutes * 60 * TICKS_PER_SECOND);
        };
        let rename = |doc: &mut MusicDocument| doc.execute("song.rename", json!({ "name": "Other" })).unwrap();
        let mut doc = new();
        long(&mut doc, 1, 20);
        long(&mut doc, 2, 20);
        rename(&mut doc);
        long(&mut doc, 3, 5);
        doc.execute("edit.steps", json!({ "steps": [names(1), names(2), names(3)] })).unwrap();
        assert!(doc.model().recordings.len() == 3 && doc.missing_assets() == json!([]));

        let mut doc = new();
        for level in 1..4 {
            long(&mut doc, level, 20);
        }
        rename(&mut doc);
        give(&mut doc, 4).unwrap();
        assert_eq!([1, 2, 3, 4].map(|level| has(&doc, level)), [false, true, true, true]);
    }

    /// Adds a recording of so many ticks to a song, whose file is not here.
    fn add_away(doc: &mut MusicDocument, asset: &AssetRef, long: i64) {
        let params = json!({ "name": "Away" });
        doc.session.execute(&Origin::person("person:local"), |model, tx| add(&mut Edit { model, tx }, Params::new(&params)?, asset, long)).unwrap();
    }

    /// A song with recordings of so many minutes, whose files are not here.
    fn long_song(minutes: &[i64]) -> MusicDocument {
        let mut doc = new();
        for (at, long) in minutes.iter().enumerate() {
            add_away(&mut doc, &AssetRef::of_bytes(at.to_string().as_bytes(), "audio/wav"), long * 60 * TICKS_PER_SECOND);
        }
        doc
    }

    /// Hands files over for the next command, as a page does with an agent's: as if those with a length sounded for
    /// so many minutes.
    fn stage(doc: &mut MusicDocument, files: &[(&[u8], Option<i64>)]) {
        for (bytes, minutes) in files {
            doc.stage_asset(&reference(bytes), bytes.to_vec()).unwrap();
            if let Some(minutes) = minutes {
                let sound = Ok((minutes * 60 * TICKS_PER_SECOND, Arc::new(Sound::default())));
                doc.shelf.decoded.lock().unwrap().insert(sha256_hex(bytes), Decoded { rate: doc.model().sample_rate, sound });
            }
        }
    }

    /// An agent's files take no room until their step names them, in the order of the steps: one that is deleted
    /// before makes room.
    #[test]
    fn a_step_that_deletes_makes_room_for_the_next() {
        let mut doc = long_song(&[25, 25]);
        let first = doc.inspect().unwrap()["recordings"][0]["id"].clone();
        let delete = json!({ "command": "edit.delete", "params": { "ids": [first] } });
        stage(&mut doc, &[(&file(1), Some(15))]);
        let error = doc.execute("edit.steps", json!({ "steps": [names(1), delete] })).unwrap_err();
        assert!(error.contains("50:00 long") && error.contains("an hour is the most"), "{error}");
        assert_eq!((held(&doc), doc.model().recordings.len()), ((0, 0), 2), "it is refused, and leaves nothing");
        stage(&mut doc, &[(&file(1), Some(15))]);
        doc.execute("edit.steps", json!({ "steps": [delete, names(1)] })).unwrap();
        assert!(doc.model().recordings.len() == 2 && has(&doc, 1));
        // So it is with the 1 GB there is for all files.
        let mut doc = new();
        add_away(&mut doc, &AssetRef { size: Some(MAX_FILES - 30_000), ..AssetRef::of_bytes(b"large", "audio/wav") }, TICKS_PER_SECOND);
        let first = doc.inspect().unwrap()["recordings"][0]["id"].clone();
        let delete = json!({ "command": "edit.delete", "params": { "ids": [first] } });
        // There is room for one of them beside it.
        stage(&mut doc, &[(&file(1), None), (&file(2), None)]);
        let error = doc.execute("edit.steps", json!({ "steps": [names(1), names(2), delete] })).unwrap_err();
        assert!(error.contains("1 GB together") && held(&doc) == (0, 0), "{error}");
        stage(&mut doc, &[(&file(1), None), (&file(2), None)]);
        doc.execute("edit.steps", json!({ "steps": [names(1), delete, names(2)] })).unwrap();
        assert_eq!(doc.model().recordings.len(), 2);
    }

    /// A batch that fails, by a file that is no sound or because it never runs, leaves the next the room it found.
    #[test]
    fn a_batch_that_fails_takes_no_room_from_the_next() {
        let broken: &[u8] = b"no sound at all";
        let names_broken =
            json!({ "command": "recording.add", "params": { "name": "Noise", "asset": { "asset": reference(broken), "mime": "audio/wav" } } });
        for runs in [true, false] {
            let mut doc = long_song(&[30]);
            stage(&mut doc, &[(&file(1), Some(25)), (broken, None)]);
            assert_eq!(held(&doc).0, 2);
            if runs {
                let error = doc.execute("edit.steps", json!({ "steps": [names(1), names_broken] })).unwrap_err();
                assert!(error.contains("unsupported-format"), "{error}");
            } else {
                [reference(&file(1)), reference(broken)].iter().for_each(|file| doc.release_asset(file));
            }
            assert_eq!((held(&doc), doc.model().recordings.len()), ((0, 0), 1), "{runs}");
            stage(&mut doc, &[(&file(2), Some(10))]);
            doc.execute("recording.add", names(2)["params"].clone()).unwrap();
            assert_eq!(doc.model().recordings.len(), 2);
        }
        // Only what waits for a command is let go of so: not what a person's import brought, and not what the song has.
        let mut doc = new();
        give(&mut doc, 1).unwrap();
        doc.stage_asset(&reference(&file(1)), file(1)).unwrap();
        doc.release_asset(&reference(&file(1)));
        assert!(has(&doc, 1));
        let id = add_whole(&mut doc, 2);
        for deleted in [false, true] {
            if deleted {
                doc.execute("edit.delete", json!({ "ids": [id] })).unwrap();
            }
            doc.stage_asset(&reference(&file(2)), file(2)).unwrap();
            doc.release_asset(&reference(&file(2)));
            assert!(has(&doc, 2), "deleted: {deleted}");
        }
    }

    /// Of two recordings that name one file and say different lengths, one is right, whichever is looked at
    /// first.
    #[test]
    fn the_length_is_looked_at_for_each_recording() {
        for longer in [false, true] {
            let mut doc = new();
            add_whole(&mut doc, 1);
            let right = doc.model().recordings[0].clone();
            let seconds = if longer { 100 } else { 1 };
            let wrong = Recording { duration: kition_kit::kdm::tick::Tick::new(seconds * TICKS_PER_SECOND).unwrap(), ..right.clone() };
            let rate = doc.model().sample_rate;
            for wrong_first in [true, false] {
                doc.shelf.decoded.lock().unwrap().clear();
                for recording in if wrong_first { [&wrong, &right] } else { [&right, &wrong] } {
                    assert_eq!(doc.shelf.sound_of(recording, rate).is_some(), std::ptr::eq(recording, &right), "{seconds} s");
                    assert!(doc.shelf.holds(&right) && !doc.shelf.holds(&wrong), "{seconds} s, the wrong one first: {wrong_first}");
                }
            }
            assert_ne!(sound_key(&right, rate), sound_key(&wrong, rate));
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use kition_kit::wasm_bindgen::prelude::*;

    use crate::__kition_kit_export::WebDocument;

    fn error(message: String) -> JsError {
        JsError::new(&message)
    }

    #[wasm_bindgen(js_class = "MusicDocument", wasm_bindgen = kition_kit::wasm_bindgen)]
    impl WebDocument {
        /// The files of the song's recordings that the engine holds: `[{ref, mime, name}]` as JSON.
        #[wasm_bindgen(js_name = heldAssets)]
        pub fn held_assets(&self) -> String {
            self.0.held_assets().to_string()
        }

        /// The bytes of a file; empty when the engine does not hold it.
        #[wasm_bindgen(js_name = assetBytes)]
        pub fn asset_bytes(&self, reference: &str) -> Vec<u8> {
            self.0.asset_bytes(reference)
        }

        /// The files the song's recordings name and the engine does not hold: `["kition-asset:…"]` as JSON.
        #[wasm_bindgen(js_name = missingAssets)]
        pub fn missing_assets(&self) -> String {
            self.0.missing_assets().to_string()
        }

        /// Reads the audio file of `recording.add`, whose parameters `params` are as JSON, after files of `beside`
        /// bytes for the same command: its bytes, `{ref, mime, name}` as JSON, and how long that is in four bytes.
        #[wasm_bindgen(js_name = readRecording)]
        pub fn read_recording(&self, params: &str, beside: f64) -> Result<Vec<u8>, JsError> {
            let params = serde_json::from_str(params).map_err(|why| error(why.to_string()))?;
            self.0.read_recording(&params, beside as u64).map_err(error)
        }

        /// Hands the engine a file the host keeps, for a command that is about to name it.
        #[wasm_bindgen(js_name = stageAsset)]
        pub fn stage_asset(&mut self, reference: &str, bytes: Vec<u8>) -> Result<(), JsError> {
            self.0.stage_asset(reference, bytes).map_err(error)
        }

        /// Lets go of a file that was staged for a command that does not run.
        #[wasm_bindgen(js_name = releaseAsset)]
        pub fn release_asset(&mut self, reference: &str) {
            self.0.release_asset(reference);
        }

        /// Hands the engine a file the host keeps; answers how long it sounds, in ticks.
        #[wasm_bindgen(js_name = giveAsset)]
        pub fn give_asset(&mut self, reference: &str, bytes: Vec<u8>) -> Result<f64, JsError> {
            self.0.give_asset(reference, bytes).map(|duration| duration as f64).map_err(error)
        }

        /// The instruments the song plays whose recordings the engine does not hold: their kinds as JSON.
        #[wasm_bindgen(js_name = missingInstruments)]
        pub fn missing_instruments(&self) -> String {
            self.0.missing_instruments().to_string()
        }

        /// Hands the engine the recordings of an instrument: what they are, as JSON, and their audio file.
        #[wasm_bindgen(js_name = giveInstrument)]
        pub fn give_instrument(&mut self, kind: &str, zones: &str, bytes: Vec<u8>) -> Result<(), JsError> {
            crate::give_instrument(kind, zones, bytes).map_err(error)?;
            self.0.heard_anew();
            Ok(())
        }

        /// The sounds `playPlan` names and the engine holds: `[{key: [low, high], recording, frames}]` as JSON.
        #[wasm_bindgen(js_name = playSounds)]
        pub fn play_sounds(&self) -> String {
            self.0.play_sounds().to_string()
        }

        /// At most `frames` samples of a recording from `from` on: the left ones, then the right ones.
        #[wasm_bindgen(js_name = soundPart)]
        pub fn sound_part(&self, recording: &str, from: f64, frames: u32) -> Result<Vec<u8>, JsError> {
            self.0.sound_part(recording, from as usize, frames as usize).map_err(error)
        }

        /// The lowest and the highest sample of each 256 of a recording.
        #[wasm_bindgen(js_name = soundPeaks)]
        pub fn sound_peaks(&self, recording: &str) -> Result<Vec<u8>, JsError> {
            self.0.sound_peaks(recording).map_err(error)
        }
    }
}
