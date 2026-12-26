//! `kition-music-model`: the Music kit's commands.
//!
//! Every command that changes a song is one transaction: it reads the song as it was
//! (`kition_music_kdm::SongModel`) and writes the transaction, or refuses and writes nothing. What it
//! would break of the song's rules (`kition_music_kdm::validate`) it refuses, and says what to do
//! instead. Parameters and answers name objects by typed ids (`track:…`).

use kition_kit::kdm::{ObjectId, Tx};
use kition_music_kdm::SongModel;
use serde_json::Value;

pub mod catalogue;
pub mod clips;
pub mod counts;
pub mod edit;
pub mod fit;
pub mod midi;
pub mod notes;
pub mod params;
pub mod play;
pub mod premises;
pub mod read;
pub mod recordings;
pub mod score;
pub mod song;
pub mod sounds;
pub mod timeline;
pub mod tracks;

pub use params::Result;
use params::{Params, invalid};

/// What a command works on: the song before it and the transaction it writes.
pub struct Edit<'a, 'b> {
    pub model: &'a SongModel,
    pub tx: &'a mut Tx<'b>,
}

/// Runs a command that changes the song.
pub fn run(model: &SongModel, tx: &mut Tx<'_>, command: &str, params: &Value) -> Result<Value> {
    let given = Params::new(params)?;
    let edit = &mut Edit { model, tx };
    match command {
        "song.set" => song::set(edit, given),
        "song.rename" => song::rename(edit, given),
        "song.setTempo" => song::set_tempo(edit, given),
        "song.setMeter" => song::set_meter(edit, given),
        "song.fit" => fit::fit(edit, given),
        "section.add" => song::add_section(edit, given),
        "section.set" => song::set_section(edit, given),
        "section.rename" => song::rename_section(edit, given),
        "section.move" => song::move_section(edit, given),
        "track.add" => tracks::add(edit, given),
        "track.set" => tracks::set(edit, given),
        "track.rename" => tracks::rename(edit, given),
        "track.move" => tracks::move_track(edit, given),
        "instrument.change" => tracks::change_instrument(edit, given),
        "instrument.set" => tracks::set_instrument(edit, given),
        "effect.apply" => tracks::apply_effect(edit, given),
        "effect.set" => tracks::set_effect(edit, given),
        "effect.move" => tracks::move_effect(edit, given),
        "send.add" => tracks::add_send(edit, given),
        "send.set" => tracks::set_send(edit, given),
        "automation.set" => tracks::set_automation(edit, given),
        "pattern.add" => notes::add_pattern(edit, given),
        "pattern.set" => notes::set_pattern(edit, given),
        "pattern.rename" => notes::rename_pattern(edit, given),
        "note.add" => notes::add(edit, given),
        "note.set" => notes::set(edit, given),
        "note.move" => notes::move_notes(edit, given),
        "note.quantize" => notes::quantize(edit, given),
        "note.humanize" => notes::humanize(edit, given),
        "recording.rename" => recordings::rename(edit, given),
        "clip.add" => clips::add(edit, given),
        "clip.set" => clips::set(edit, given),
        "clip.move" => clips::move_clips(edit, given),
        "clip.split" => clips::split(edit, given),
        "clip.makeUnique" => clips::make_unique(edit, given),
        "edit.delete" => edit::delete(edit, given),
        "edit.duplicate" => edit::duplicate(edit, given),
        _ => Err(invalid(format!("{command} is not a command that changes a song"))),
    }
}

/// Runs a command that only reads the song.
pub fn read(model: &SongModel, command: &str, params: &Value) -> Result<Value> {
    let given = Params::new(params)?;
    match command {
        "file.inspect" => Ok(read::song(model)),
        "pattern.get" => read::pattern(model, given),
        "preset.list" => read::presets(given),
        _ => Err(invalid(format!("{command} is not a command that reads a song"))),
    }
}

impl Edit<'_, '_> {
    /// Creates an object at the end of a list, or before the one named.
    pub(crate) fn add(&mut self, owner: &ObjectId, field: &str, ty: &str, fields: Value, at: Option<usize>) -> Result<ObjectId> {
        let id = self.tx.create(ty, kition_music_kdm::fields(fields))?;
        let at = match at {
            Some(at) => at,
            None => self.tx.list_items(owner, field)?.len(),
        };
        self.tx.list_insert(owner, field, at, &id)?;
        Ok(id)
    }

    /// Takes an object out of a list and deletes it.
    pub(crate) fn drop(&mut self, owner: &ObjectId, field: &str, id: &ObjectId) -> Result<()> {
        if let Some(at) = self.tx.list_items(owner, field)?.iter().position(|item| item == id) {
            self.tx.list_remove(owner, field, at)?;
        }
        Ok(self.tx.delete(id)?)
    }

    /// Sets a field when it differs from what it holds.
    pub(crate) fn put(&mut self, id: &ObjectId, field: &str, value: Value) -> Result<bool> {
        let held = self.tx.get(id, field)?;
        let same = held == value || (held.as_f64().is_some() && held.as_f64() == value.as_f64());
        if !same {
            self.tx.set(id, field, value)?;
        }
        Ok(!same)
    }
}
