//! `kition-music-kit`: the Music kit's engine (`kit.music`) on the Kition SDK, engine contract 2.
//!
//! A song is a KDM state (`kition-music-kdm`), its `.kmusic` file the content of that state. A
//! command is one transaction of it (`kition-music-model`). The same document runs in the page as
//! WebAssembly under the kit's editor (`web/`) and headless as `kition-music`.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use kition_kit::kdm::{ActorId, KdmState, ObjectId, Origin, UndoScope, Version};
use kition_kit::outputs::Outputs;
use kition_kit::session::{Damage, KitSession, KitSessionDocument, MemoryBlobs, SavedState, history_scope};
use kition_kit::{KitCommand, KitDocument};
use kition_music_kdm::SongModel;
use kition_music_kdm::file::{self, Assets, FileBase};
use kition_music_model::counts::Counts;
use kition_music_model::{catalogue, premises};
use kition_music_picture::{Arrangement, arrangement};
use kition_music_sound::Listened;
use serde_json::{Value, json};

mod files;
mod instruments;
mod play;
mod recordings;
mod sound;
mod state;

pub use files::{EXPORTS, SANDBOXED};
pub use instruments::give_instrument;

/// The file extension a song opens and saves.
pub const EXTENSION: &str = "kmusic";

/// What `inspect` says of the editor rather than of the song: nothing. What the editor shows and
/// has selected is the editor's own.
pub const EDITOR_STATE: &[&str] = &[];

/// One open song.
pub struct MusicDocument {
    session: KitSession<SongModel>,
    /// The audio files of its recordings, as far as they are here.
    shelf: recordings::Shelf,
    /// What the file holds: a save of its version writes the same bytes.
    base: Option<FileBase>,
    /// What the last `save` wrote, taken as the base by `mark_saved` once the host has stored it.
    saving: Mutex<Option<FileBase>>,
    revision: u64,
    /// Whether the file holds the song.
    saved: SavedState,
    /// The audio files given again for recordings the song has already: no change of the song, and the file is
    /// to carry them.
    brought: Brought,
    /// The picture of the song, with the revision it was drawn at.
    drawn: Mutex<Option<(u64, Arc<Arrangement>)>>,
    /// What the whole song measures, with the revision it was rendered at.
    listened: Mutex<Option<(u64, Arc<Listened>)>>,
    /// The files an export made, until they are taken.
    outputs: Outputs,
    /// Which of them the last `file.export` made, and which the last export in steps: the next of its
    /// kind forgets what nobody took of it, and leaves the other's.
    exported: [Vec<String>; 2],
    /// An export that is rendered a little at a time, and how many there were.
    job: Option<sound::WavJob>,
    jobs: u64,
}

/// Bytes are opened as a song only under a `.kmusic` name.
fn check_name(name: &str) -> Result<(), String> {
    let extension = std::path::Path::new(name).extension().map(|extension| extension.to_string_lossy().to_ascii_lowercase());
    if extension.as_deref() == Some(EXTENSION) { Ok(()) } else { Err(format!("a song is a .kmusic file, not {name:?}")) }
}

/// A new song's name: the file's, without its folder and extension.
fn name_of(file: &str) -> String {
    let stem = std::path::Path::new(file).file_stem().map(|stem| stem.to_string_lossy().chars().take(200).collect::<String>()).unwrap_or_default();
    if stem.trim().is_empty() { "Song".to_owned() } else { stem }
}

impl MusicDocument {
    fn attach(kdm_state: KdmState, base: Option<FileBase>, assets: Assets) -> Result<Self, String> {
        let session = KitSession::from_kdm_state(kdm_state, Box::new(MemoryBlobs::default()))?;
        Ok(Self {
            saved: SavedState::opened(session.kdm_state()),
            shelf: recordings::Shelf::of(session.model(), assets, file::MAX_FILE),
            session,
            base,
            saving: Mutex::new(None),
            revision: 0,
            brought: Brought::default(),
            drawn: Mutex::new(None),
            listened: Mutex::new(None),
            outputs: Outputs::default(),
            exported: Default::default(),
            job: None,
            jobs: 0,
        })
    }

    pub fn model(&self) -> &SongModel {
        self.session.model()
    }

    pub fn version(&self) -> Version {
        self.session.version()
    }

    /// An edit was made, by anybody but a save of the file from elsewhere.
    fn changed(&mut self, damage: &Damage) {
        if *damage != Damage::None {
            self.revision += 1;
            self.saved.changed();
            self.shelf.keep(self.session.model());
        }
    }

    /// A step was taken back or made again, or another's change came in: the song may be what its file holds.
    fn stepped(&mut self, damage: &Damage) {
        self.changed(damage);
        self.saved.stepped(self.session.kdm_state());
    }

    /// `file.inspect`: the song's structure, and which of its audio files are not there.
    fn structure(&self, params: &Value) -> Result<Value, String> {
        let mut song = kition_music_model::read(self.model(), "file.inspect", params)?;
        self.mark_missing(&mut song);
        Ok(song)
    }

    /// The picture of the whole song, drawn once for each revision.
    fn picture(&self) -> Arc<Arrangement> {
        let mut drawn = self.drawn.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match &*drawn {
            Some((at, picture)) if *at == self.revision => picture.clone(),
            _ => {
                let picture = Arc::new(arrangement(self.model()));
                *drawn = Some((self.revision, picture.clone()));
                picture
            }
        }
    }

    /// Whether anybody, the person or an agent, has a step to take back (`undo`) or to make again: the
    /// commands are enabled then.
    fn can_step(&self, undo: bool) -> bool {
        let state = self.session.kdm_state();
        [UndoScope::Person, UndoScope::Agent].into_iter().any(|scope| if undo { state.can_undo_in(scope) } else { state.can_redo_in(scope) })
    }

    /// Each command's parameters and whether it changes the song; read once, they do not change with it.
    fn known(command: &str) -> Option<&'static (Value, bool)> {
        static KNOWN: std::sync::OnceLock<std::collections::HashMap<String, (Value, bool)>> = std::sync::OnceLock::new();
        KNOWN
            .get_or_init(|| {
                catalogue::commands(true, true)
                    .into_iter()
                    .map(|command| (command.id, (command.schema.unwrap_or_default(), command.mutates)))
                    .collect()
            })
            .get(command)
    }

    /// Runs a command that changes the song, as one step of `origin`.
    fn edit(&mut self, command: &str, params: &Value, origin: &Origin) -> Result<Value, String> {
        let (answer, damage) = self.session.execute(origin, |model, tx| kition_music_model::run(model, tx, command, params))?;
        self.changed(&damage);
        Ok(answer)
    }

    /// Runs a command, one of several or by itself.
    fn run(&mut self, command: &str, params: Value, origin: &Origin) -> Result<Value, String> {
        let Some((schema, mutates)) = Self::known(command) else { return Err(format!("unknown command {command}")) };
        let params = if params.is_null() { json!({}) } else { params };
        if !params.is_object() {
            return Err("invalid-params: params must be an object".into());
        }
        // A key the command does not take is refused, not ignored (platform rule E7a).
        kition_kit::schema::refuse_unknown(command, schema, &params).map_err(|error| format!("invalid-params: {error}"))?;
        match command {
            "edit.undo" | "edit.redo" => {
                let scope = history_scope(&params, origin).map_err(|error| error.to_string())?;
                let (done, damage) = if command == "edit.undo" { self.undo_in(scope)? } else { self.redo_in(scope)? };
                Ok(json!({ "done": done, "damage": damage }))
            }
            "edit.steps" => self.steps(&params, origin),
            "file.properties" => self.properties(&params, origin),
            "file.render" => self.render_view(&params),
            "file.export" => self.export_file(&params),
            "song.measure" => self.measure(&params),
            "file.import" => self.import_file(&params, origin),
            "file.inspect" => self.structure(&params),
            "recording.add" => self.add_recording(&params, origin),
            _ if *mutates => self.edit(command, &params, origin),
            _ => Ok(kition_music_model::read(self.model(), command, &params)?),
        }
    }

    /// `edit.steps {steps}`: several commands as one step to undo, all or none.
    fn steps(&mut self, params: &Value, origin: &Origin) -> Result<Value, String> {
        let steps = params.get("steps").and_then(Value::as_array).filter(|steps| !steps.is_empty());
        let steps = steps.ok_or("invalid-params: `steps` names no command")?;
        let (count, most) = (steps.len(), catalogue::MAX_STEPS);
        if count > most {
            return Err(format!(
                "invalid-params: `steps` has {count} commands, and {most} is the most: split them between two calls, each of them one step to undo"
            ));
        }
        let commands: Vec<&str> = steps.iter().map(|step| step.get("command").and_then(Value::as_str).unwrap_or_default()).collect();
        let is_step = |command: &str| {
            let own = command == "recording.add" || !catalogue::OF_THE_DOCUMENT.contains(&command);
            own && Self::known(command).is_some_and(|(_, mutates)| *mutates)
        };
        if let Some((at, command)) = commands.iter().enumerate().find(|(_, command)| !is_step(command)) {
            return Err(format!("invalid-params: `steps[{at}].command` is {command:?}, which is no step"));
        }
        let scope = history_scope(&Value::Null, origin)?;
        let before = Before { revision: self.revision, brought: self.brought.back, depth: self.session.undo_depth(scope), marks: self.shelf.marks() };
        self.session.begin_undo_group()?;
        let mut results: Vec<Value> = Vec::new();
        let done = commands.iter().zip(steps).try_for_each(|(command, step)| {
            let params = filled(step.get("params").unwrap_or(&Value::Null), &results);
            results.push(self.run(command, params, origin)?);
            Ok(())
        });
        if let Err(refused) = done {
            self.take_back(before, scope).map_err(|error| format!("{refused}; {error}"))?;
            return Err(refused);
        }
        self.session.end_undo_group();
        Ok(json!({ "results": results }))
    }

    /// Ends the open group of steps and leaves nothing of it in the song.
    fn take_back(&mut self, before: Before, scope: UndoScope) -> Result<(), String> {
        match self.session.cancel_undo_group() {
            Ok(damage) => {
                self.stepped(&damage);
                self.shelf.take_back(before.marks);
                // The song is what it was, and its file with it.
                self.revision = before.revision;
                self.brought.back = before.brought;
                return Ok(());
            }
            // It is taken back, and the song could not be read again: there is nothing to undo.
            Err(error) if !self.session.in_undo_group() => return Err(error.into()),
            Err(_) => {}
        }
        // Others have a part of the steps by now. So the steps are undone, for them too: all of them, also where
        // they went out in several parts, which are a step to undo each. A redo may bring back what they name,
        // so its files stay.
        self.session.end_undo_group();
        let mut more = self.revision != before.revision;
        while more {
            let (done, _) = self.undo_in(scope)?;
            more = done && self.session.undo_depth(scope) > before.depth;
        }
        Ok(())
    }
}

/// How many audio files were given again for recordings that had lost theirs.
#[derive(Default)]
struct Brought {
    back: u64,
    /// Those that the last save wrote.
    given: AtomicU64,
    /// Those that the song's file carries.
    in_file: u64,
}

/// What a gesture started from.
struct Before {
    revision: u64,
    brought: u64,
    /// How many steps there were to undo.
    depth: usize,
    marks: recordings::Marks,
}

/// `value` with the id the step number `n` answered in place of every `$n`.
fn filled(value: &Value, results: &[Value]) -> Value {
    match value {
        Value::String(text) => {
            let answered = text.strip_prefix('$').and_then(|at| at.parse().ok()).and_then(|at: usize| results.get(at)?.get("id"));
            answered.unwrap_or(value).clone()
        }
        Value::Array(items) => items.iter().map(|item| filled(item, results)).collect(),
        Value::Object(members) => members.iter().map(|(name, value)| (name.clone(), filled(value, results))).collect(),
        _ => value.clone(),
    }
}

impl KitDocument for MusicDocument {
    /// An object-model batch leaves a song whose rules hold, as every command does: the repair is
    /// part of the batch's own step. One that adds more notes or clips than a song holds is refused, as a
    /// command is.
    fn batch_settler(&self) -> Option<kition_kit::BatchSettler> {
        let before = Counts::of(self.model());
        Some(Box::new(move |tx| {
            kition_music_kdm::validate::repair(tx, None)?;
            Ok(before.check(tx)?)
        }))
    }

    fn batch_applied(&mut self) {
        self.changed(&Damage::Full);
    }

    /// Opens a `.kmusic` file. Refuses other names, and files that are not songs (`not-music: …`),
    /// damaged (`damaged: …`) or newer (`newer-version: …`).
    fn open(name: &str, bytes: &[u8]) -> Result<Self, String> {
        check_name(name)?;
        let opened = file::open_file(bytes, ActorId::random())?;
        Self::attach(opened.kdm_state, Some(opened.base), opened.assets)
    }

    /// A new, empty song named after its file. A song has no size of its own.
    fn create(name: &str, _width: u32, _height: u32) -> Result<Self, String> {
        Self::attach(kition_music_kdm::create_kdm_state(&name_of(name), ActorId::random(), &Origin::system("create"))?, None, Assets::new())
    }

    fn fork_file(bytes: &[u8], _format: &str) -> Result<Vec<u8>, String> {
        kition_kit::session::fork_embedded(bytes, kition_music_kdm::schema(), file::embedded_kdm_state, file::replace_kdm_state)
    }

    fn instantiate_format(
        bytes: &[u8],
        format: &str,
        params: &kition_kit::template::InstantiateFormatParams,
    ) -> Result<kition_kit::template::InstantiatedFormat, kition_kit::template::TemplateError> {
        kition_kit::session::instantiate_embedded(
            bytes,
            format,
            params,
            kition_music_kdm::schema(),
            file::embedded_kdm_state,
            file::replace_kdm_state,
        )
    }

    fn width(&self) -> u32 {
        self.picture().picture.width
    }

    fn height(&self) -> u32 {
        self.picture().picture.height
    }

    fn summary(&self) -> String {
        let seconds = files::seconds(self.model());
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }

    fn revision(&self) -> u64 {
        self.revision
    }

    fn dirty(&self) -> bool {
        self.saved.unsaved() || self.brought.back != self.brought.in_file
    }

    fn render(&self, x: f64, y: f64, scale: f64, width: u32, height: u32) -> Result<Vec<u8>, String> {
        Ok(kition_kit::raster::render(self.picture().picture.frame(), x, y, scale, width, height))
    }

    fn render_area(&self, x0: i32, y0: i32, x1: i32, y1: i32, width: u32, height: u32) -> Result<Vec<u8>, String> {
        Ok(kition_kit::raster::render_area(self.picture().picture.frame(), x0, y0, x1, y1, width, height))
    }

    fn execute(&mut self, command: &str, params: Value) -> Result<Value, String> {
        self.execute_as(command, params, &Origin::person("person:local"))
    }

    /// The song's structure (`file.inspect`), and whether the person has a step of their own to undo and to redo.
    fn inspect(&self) -> Result<Value, String> {
        let mut song = self.structure(&json!({}))?;
        if let Some(song) = song.as_object_mut() {
            song.insert("canUndo".into(), json!(self.session.can_undo()));
            song.insert("canRedo".into(), json!(self.session.can_redo()));
        }
        Ok(song)
    }

    fn commands(&self) -> Vec<KitCommand> {
        let mut commands = catalogue::commands(self.can_step(true), self.can_step(false));
        kition_kit::files::declare(&mut commands, files::FILES);
        commands
    }

    /// Asked after every change, so answered without building the command table.
    fn disabled_commands(&self) -> Vec<String> {
        [("edit.undo", true), ("edit.redo", false)].into_iter().filter(|(_, undo)| !self.can_step(*undo)).map(|(id, _)| id.to_owned()).collect()
    }

    /// The song as a `.kmusic` file: its content, no history, with the audio files no host keeps for it.
    /// The same song gives the same bytes.
    fn save(&self, name: Option<&str>) -> Result<Vec<u8>, String> {
        name.map_or(Ok(()), check_name)?;
        let saved = file::save_package(self.session.kdm_state(), self.base.as_ref(), &self.shelf.carried())?;
        *self.saving.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(saved.base);
        self.saved.gave(self.session.kdm_state());
        self.brought.given.store(self.brought.back, Ordering::Relaxed);
        Ok(saved.bytes)
    }

    fn mark_saved(&mut self) {
        if let Some(base) = self.saving.get_mut().unwrap_or_else(std::sync::PoisonError::into_inner).take() {
            self.base = Some(base);
        }
        self.saved.saved(self.session.kdm_state());
        self.brought.in_file = *self.brought.given.get_mut();
    }

    /// What the last save wrote is in no file of the song: it was a copy, or it could not be written.
    fn save_dropped(&mut self) {
        *self.saving.get_mut().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        self.saved.dropped();
    }

    /// `music_check`: what is missing, silent or probably not meant, errors first.
    fn check(&self) -> Vec<kition_kit::diagnostics::Diagnostic> {
        let mut found = kition_music_check::check(self.model());
        // Asked first: what of its files cannot be played is known then.
        let heard = self.sound_to_check();
        kition_music_check::files(self.model(), &|recording| self.shelf.holds(recording), &mut found);
        match heard {
            Some(Ok(heard)) => kition_music_check::sound(self.model(), Some(&heard), &mut found),
            Some(Err(why)) => kition_music_check::unplayable(&why, &mut found),
            None => kition_music_check::sound(self.model(), None, &mut found),
        }
        found
    }

    fn export(&self, format: &str, options: &Value) -> Result<Vec<u8>, String> {
        self.export_bytes(format, options)
    }

    fn take_output(&mut self, id: &str, max: Option<usize>) -> Result<Vec<u8>, String> {
        self.outputs.take(id, max)
    }

    fn exports() -> Vec<&'static str> {
        EXPORTS.to_vec()
    }

    /// Takes a save of the file from elsewhere into the open song, as one `system` step that is in
    /// nobody's undo. A file of another song is not taken (`false`).
    fn reconcile_reread(&mut self, fresh: &Self) -> Result<bool, String> {
        if fresh.session.kdm_state().doc_id() != self.session.kdm_state().doc_id() {
            return Ok(false);
        }
        let before = kition_kit::session::state(self.session.kdm_state())?;
        let after = kition_kit::session::state(fresh.session.kdm_state())?;
        if before != after {
            let schema = kition_music_kdm::schema();
            let ((), damage) =
                self.session.execute(&Origin::system("import"), |_, tx| kition_kit::session::write_state(tx, &schema, &before, &after))?;
            self.revision += u64::from(damage != Damage::None);
        }
        let steps = self.can_step(true) || self.can_step(false);
        self.shelf.read_again(self.session.model(), &fresh.shelf, steps);
        self.base.clone_from(&fresh.base);
        self.saved.took_in(self.session.kdm_state(), true);
        *self.saving.get_mut().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        Ok(true)
    }

    /// What an agent's write is refused for when another changed it since the agent read the song.
    fn under(&self, command: &str, params: &Value) -> Result<Option<kition_kit::Under>, String> {
        Ok(Some(match command {
            "edit.undo" | "edit.redo" => {
                let scope = history_scope(params, &Origin::agent("agent")).map_err(|error| error.to_string())?;
                premises::under_history(self.session.kdm_state(), scope, command == "edit.undo")
            }
            _ => premises::under(self.model(), command, params),
        }))
    }

    /// Every command names what it acts on in its own parameters.
    fn set_context(&mut self, context: &kition_kit::CallContext) -> Result<(), String> {
        if context.is_empty() {
            return Ok(());
        }
        Err("a song's commands name what they act on in their own parameters (`id`, `ids`, `track`, `start`): leave out `target`, `on` and `at`"
            .into())
    }
}

impl KitSessionDocument for MusicDocument {
    type Model = SongModel;

    fn session(&self) -> &KitSession<SongModel> {
        &self.session
    }

    fn session_mut(&mut self) -> &mut KitSession<SongModel> {
        &mut self.session
    }

    fn execute_as(&mut self, command: &str, params: Value, origin: &Origin) -> Result<Value, String> {
        let waiting = self.shelf.waiting_for(command, &params);
        let revision = self.revision;
        // A page of notes for a caller of the kit's tools is one that reaches it whole.
        let page = (command == "pattern.get" && kition_kit::dispatch::takes_listed_form(origin.kind))
            .then(|| params.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize);
        let mut done = self.run(command, params, origin);
        if let (Some(offset), Ok(answer)) = (page, &mut done) {
            kition_music_model::read::fit_page(answer, offset);
        }
        if done.is_err() {
            waiting.iter().for_each(|hash| self.shelf.drop_file(hash));
        } else if self.revision != revision {
            self.shelf.pass_over();
        }
        done
    }

    fn import_changes(&mut self, bytes: &[u8]) -> Result<Damage, String> {
        let damage = self.session.import_changes(bytes)?;
        self.stepped(&damage);
        Ok(damage)
    }

    fn merge_changes(&mut self, bytes: &[u8], origin: &Origin) -> Result<(Option<UndoScope>, Damage), String> {
        let (scope, damage) = self.session.merge_changes(bytes, origin)?;
        self.changed(&damage);
        Ok((scope, damage))
    }

    fn restore_state(&mut self, snapshot: &[u8], origin: &Origin) -> Result<Damage, String> {
        let damage = self.session.restore_state(snapshot, origin)?;
        self.changed(&damage);
        Ok(damage)
    }

    fn undo(&mut self) -> Result<(bool, Damage), String> {
        self.undo_in(UndoScope::Person)
    }

    fn redo(&mut self) -> Result<(bool, Damage), String> {
        self.redo_in(UndoScope::Person)
    }

    fn undo_in(&mut self, scope: UndoScope) -> Result<(bool, Damage), String> {
        let (done, damage) = self.session.undo_in(scope)?;
        self.stepped(&damage);
        Ok((done, damage))
    }

    fn redo_in(&mut self, scope: UndoScope) -> Result<(bool, Damage), String> {
        let (done, damage) = self.session.redo_in(scope)?;
        self.stepped(&damage);
        Ok((done, damage))
    }
}

/// The object an id of the parameters names.
fn object(id: &str) -> ObjectId {
    kition_music_model::params::bare(id)
}

kition_kit::export_kit_document!(MusicDocument as "MusicDocument");
kition_kit::export_kit_session!(MusicDocument as "MusicDocument");

#[cfg(test)]
mod tests {
    use super::*;

    /// Steps the others have by then are undone for them, however many parts they went out in, and what was
    /// done before the gesture stays.
    #[test]
    fn a_refused_gesture_others_have_a_part_of_is_undone() {
        fn rename(doc: &mut MusicDocument, name: &str) {
            doc.execute("song.rename", json!({ "name": name })).unwrap();
        }
        for parts in 0..3 {
            let mut doc = MusicDocument::create("Tune.kmusic", 0, 0).unwrap();
            let mut seq = 0;
            let mut agree = |doc: &mut MusicDocument| {
                seq += 1;
                let pending = doc.session.export_live().unwrap();
                doc.session.accept_live(seq, &pending).unwrap();
            };
            doc.session.start_live(0).unwrap();
            rename(&mut doc, "Mine");
            agree(&mut doc);
            let scope = UndoScope::Person;
            let before = Before { revision: doc.revision, brought: doc.brought.back, depth: doc.session.undo_depth(scope), marks: doc.shelf.marks() };
            doc.session.begin_undo_group().unwrap();
            for part in 0..parts {
                rename(&mut doc, &format!("Part {part}"));
                agree(&mut doc);
            }
            rename(&mut doc, "Rest");
            doc.take_back(before, scope).unwrap();
            assert_eq!((doc.model().name.as_str(), doc.session.in_undo_group()), ("Mine", false), "{parts} parts");
            assert_eq!(doc.session.undo_depth(scope), 1, "{parts} parts");
            doc.execute("edit.undo", json!({})).unwrap();
            assert_eq!(doc.model().name, "Tune", "{parts} parts");
        }
    }
}
