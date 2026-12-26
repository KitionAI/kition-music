//! What a write is based on. An agent's write names the version of the song it was decided on, and is
//! refused when another changed since what is said here (`kition_kit::KitDocument::under`).

use std::collections::BTreeSet;

use kition_kit::kdm::UndoScope;
use kition_kit::kdm::{KdmState, ObjectId};
use kition_kit::{Premise, Under, Within};
use kition_music_kdm::{Clip, SongModel, root_id, types};
use serde_json::Value;

use crate::params::{bare, named, typed};

/// Parameters that point at something the command does not change: it has to be there, no more.
const POINTS_AT: [&str; 6] = ["before", "output", "pattern", "recording", "submix", "track"];

fn song<'a>(fields: impl IntoIterator<Item = &'a str>) -> Premise {
    Premise::on(typed(types::SONG, &root_id())).fields(fields)
}

/// What moving all the music rests on: each clip and each automation is written again or dropped, so
/// every one of them is held by its own id, and none may come or go; a track put in meanwhile would
/// stay where it is.
fn music(model: &SongModel) -> (Vec<Premise>, Within) {
    let on = |ty: &str, id: &ObjectId, fields: &[&str]| Premise::on(typed(ty, id)).fields(fields.iter().copied()).positions([""; 0]);
    let whole = |ty: &str, id: &ObjectId| Premise::on(typed(ty, id)).positions([""; 0]);
    let mut held = Vec::new();
    let mut patterns = BTreeSet::new();
    for track in &model.tracks {
        held.push(on(types::TRACK, &track.id, &["clips", "automations"]));
        held.extend(track.instrument.iter().map(|instrument| on(types::INSTRUMENT, &instrument.id, &["automations"])));
        held.extend(track.effects.iter().map(|effect| on(types::EFFECT, &effect.id, &["automations"])));
        held.extend(track.sends.iter().map(|send| on(types::SEND, &send.id, &["automations"])));
        let automations = track.automations.iter().chain(track.instrument.iter().flat_map(|instrument| &instrument.automations));
        let automations = automations.chain(track.effects.iter().flat_map(|effect| &effect.automations));
        let automations = automations.chain(track.sends.iter().flat_map(|send| &send.automations));
        held.extend(automations.map(|automation| whole(types::AUTOMATION, &automation.id)));
        held.extend(track.clips.iter().map(|clip| whole(types::CLIP, &clip.id)));
        patterns.extend(track.clips.iter().filter_map(|clip| clip.pattern.as_ref()));
    }
    // Where a clip goes on in its pattern follows from how long that is.
    held.extend(patterns.into_iter().map(|pattern| on(types::PATTERN, pattern, &["duration"])));
    let tracks = Within { parent: typed(types::SONG, &root_id()), field: "tracks".into(), from: 0, to: model.tracks.len() + 1, time: None };
    (held, tracks)
}

/// What `command` reads of the song beside the objects it names in `id` and `ids`, which are held whole.
pub fn under(model: &SongModel, command: &str, params: &Value) -> Under {
    let given = |name: &str| params.get(name).filter(|value| !value.is_null());
    let sections = |fields: &[&str]| -> Vec<Premise> {
        model.song().sections.iter().map(|section| Premise::on(typed(types::SECTION, &section.id)).fields(fields.iter().copied())).collect()
    };
    let ids = ["id", "ids"].into_iter().filter_map(given).flat_map(|ids| ids.as_array().map_or(std::slice::from_ref(ids), Vec::as_slice));
    let ids: BTreeSet<ObjectId> = ids.filter_map(Value::as_str).map(bare).collect();
    let clips = || model.tracks.iter().flat_map(|track| &track.clips).filter(|clip| ids.contains(&clip.id));
    // Of a recording that is at another moment of the song then, and begins at the same one of itself.
    let recorded = |stays: &dyn Fn(&Clip) -> bool| clips().any(|clip| clip.recording.is_some() && !stays(clip));
    let units = |name: &str| given(name).and_then(Value::as_i64);
    let pattern = |id: &ObjectId, fields: &[&str]| Premise::on(typed(types::PATTERN, id)).fields(fields.iter().copied()).positions([""; 0]);
    // The patterns of the notes that are named.
    let homes = |fields: &[&str]| -> Vec<Premise> {
        let homes: BTreeSet<&ObjectId> = ids.iter().filter_map(|id| model.pattern_of(id)).map(|pattern| &pattern.id).collect();
        homes.into_iter().map(|id| pattern(id, fields)).collect()
    };
    // They count phrases and seconds, and move all the music after a section.
    let moves_music =
        matches!(command, "song.fit" | "section.move") || command == "edit.duplicate" && ids.iter().any(|id| model.section(id).is_some());
    // As long as its pattern.
    let whole = command == "clip.add" && given("duration").is_none() && given("pattern").is_some();
    let mut premises = match command {
        _ if moves_music => [vec![song(["map", "sections"])], sections(&["start", "duration", "fit", "phrase"])].concat(),
        "song.set" => vec![song(params.as_object().into_iter().flatten().map(|(name, _)| name.as_str()))],
        "song.rename" => vec![song(["name"])],
        "file.properties" if given("set").is_some() => vec![song(["name"])],
        "song.setTempo" => vec![song(["map.tempos"])],
        // Sections lie on its bar lines.
        "song.setMeter" => [vec![song(["map.meters", "sections"])], sections(&["start", "duration"])].concat(),
        // To the end of the recording, which the tempos say where it is.
        "clip.add" if given("recording").is_some() && given("duration").is_none() => vec![song(["map.tempos"])],
        "clip.add" if whole => given("pattern").and_then(Value::as_str).map(|id| pattern(&bare(id), &["duration"])).into_iter().collect(),
        "clip.move" if recorded(&|_| units("startBy").unwrap_or(0) == 0) => vec![song(["map.tempos"])],
        "clip.set" if given("sourceIn").is_none() && recorded(&|clip| units("start").is_none_or(|start| start == clip.start.units())) => {
            vec![song(["map.tempos"])]
        }
        "edit.duplicate" if recorded(&|_| false) => vec![song(["map.tempos"])],
        // Where the second part goes on in the pattern.
        "clip.split" => clips().filter_map(|clip| clip.pattern.as_ref()).map(|id| pattern(id, &["duration"])).collect(),
        // Only their velocities change: of a pattern, those of all its notes.
        "note.humanize" if units("time") == Some(0) => {
            given("pattern").and_then(Value::as_str).map(|id| pattern(&bare(id), &["notes"])).into_iter().collect()
        }
        // Each keeps to its side of the others of its pitch, and to the pattern.
        "note.humanize" => homes(&["duration", "notes"]),
        "note.quantize" => homes(&["duration"]),
        _ => Vec::new(),
    };
    // A pattern notes are added to is changed, so held whole.
    let pointed = POINTS_AT.iter().filter(|name| !(**name == "pattern" && (whole || command.starts_with("note."))));
    let sampled = given("instrument").and_then(|instrument| instrument.get("recording"));
    for id in pointed.filter_map(|name| given(name)).chain(sampled).filter(|id| id.is_string()) {
        premises.push(Premise::on(id.clone()).fields([""; 0]).positions([""; 0]));
    }
    let mut within = Vec::new();
    if moves_music {
        let (held, tracks) = music(model);
        premises.extend(held);
        within.push(tracks);
    }
    Under { premises, within, ..Under::default() }
}

/// What the next step to take back, or to make again, wrote.
pub fn under_history(state: &KdmState, scope: UndoScope, undo: bool) -> Under {
    let touched = if undo { state.undo_touches_in(scope) } else { state.redo_touches_in(scope) };
    let premises = touched
        .into_iter()
        .map(|touch| {
            let id = kition_kit::kdm::ObjectId::from_string(&touch.id);
            Premise {
                id: Value::String(state.object_type(&id).map_or(touch.id, |ty| named(&ty, &id))),
                fields: touch.fields.map(|fields| fields.into_iter().collect()),
                ..Premise::default()
            }
        })
        .collect();
    Under { premises, ..Under::default() }
}
