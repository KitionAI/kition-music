//! The command table: what each command does, its parameters and what it answers. A position or a
//! length in the music is an integer of the unit `beat`, a time of the clock one of the unit `tick`:
//! hosts read and write them as quarter notes and as seconds.

use kition_kit::KitCommand;
use kition_music_kdm::types;
use serde_json::{Map, Value, json};

use crate::fit::MAX_TEMPO_CHANGE;
use crate::notes::{MAX_ADDED, MAX_SEED};
use crate::read::MAX_READ;
use crate::song::{SCALES, TONICS};
use crate::sounds::{Family, all};
use crate::tracks::DB;

/// The most commands one `edit.steps` runs.
pub const MAX_STEPS: usize = 1_000;

fn node(ty: &str, description: &str) -> Value {
    json!({ "type": ty, "description": description })
}

fn text(description: &str) -> Value {
    node("string", description)
}

/// A text whose name could be taken for a file's: it names an object of the song, or holds bytes.
fn not_a_file(node: Value) -> Value {
    with(node, &[("notFile", json!(true))])
}

fn flag(description: &str) -> Value {
    node("boolean", description)
}

fn with(mut node: Value, members: &[(&str, Value)]) -> Value {
    if let Some(object) = node.as_object_mut() {
        object.extend(members.iter().map(|(name, value)| ((*name).to_owned(), value.clone())));
    }
    node
}

fn need(node: Value) -> Value {
    with(node, &[("required", json!(true))])
}

fn number(least: f64, most: f64, description: &str) -> Value {
    with(node("number", description), &[("minimum", json!(least)), ("maximum", json!(most))])
}

fn decibels(description: &str) -> Value {
    with(number(DB.0, DB.1, description), &[("unit", json!("dB"))])
}

fn whole(least: i64, most: i64, description: &str) -> Value {
    with(node("integer", description), &[("minimum", json!(least)), ("maximum", json!(most))])
}

fn beat(description: &str) -> Value {
    with(node("integer", description), &[("unit", json!("beat"))])
}

fn tick(description: &str) -> Value {
    with(node("integer", description), &[("unit", json!("tick"))])
}

fn choice(words: &[&str], description: &str) -> Value {
    with(text(description), &[("enum", json!(words))])
}

fn ids(description: &str) -> Value {
    with(node("array", description), &[("items", json!({ "type": "string" }))])
}

fn object(properties: Value) -> Value {
    json!({ "type": "object", "additionalProperties": false, "properties": properties })
}

fn list(description: &str, properties: Value) -> Value {
    with(node("array", description), &[("items", object(properties))])
}

/// A value, or `null` to take it away.
fn or_null(value: Value) -> Value {
    let description = value.get("description").cloned().unwrap_or_default();
    json!({ "description": description, "oneOf": [value, { "type": "null" }] })
}

fn color(description: &str) -> Value {
    json!({ "type": "object", "description": description, "additionalProperties": true, "x-khp-type": "kdm.Color" })
}

fn asset(description: &str) -> Value {
    json!({ "type": "object", "description": description, "additionalProperties": true, "x-khp-type": "kdm.AssetRef" })
}

/// The parameters of an instrument or an effect, by name.
fn params(description: &str) -> Value {
    json!({ "type": "object", "description": description, "additionalProperties": true })
}

fn kinds(family: Family, description: &str) -> Value {
    let known = all(family);
    choice(&known.iter().map(|sound| sound.kind).collect::<Vec<_>>(), description)
}

fn note(description: &str, id: bool) -> Value {
    let must = |node: Value| if id { node } else { need(node) };
    let mut members = Map::new();
    if id {
        members.insert("id".into(), need(text("The note (`note:…`)")));
    }
    members.insert("start".into(), must(beat("Where it starts, from the start of the pattern")));
    members.insert("duration".into(), must(beat("How long it is, above 0")));
    members.insert(
        "pitch".into(),
        must(whole(0, 127, "Its MIDI note number: 60 is middle C; a drum kit plays 36 as kick, 38 as snare, 42 as closed hat")),
    );
    members.insert("velocity".into(), number(0.0, 1.0, "How hard it is played, above 0 (0.8 in a new note)"));
    members.insert("muted".into(), flag("Kept but not heard"));
    list(description, Value::Object(members))
}

/// A command that changes the song. What it does is said by `description`.
fn change(id: &str, title: &str, description: &str, schema: Value) -> KitCommand {
    KitCommand {
        id: id.into(),
        title: title.into(),
        description: description.into(),
        schema: Some(schema),
        mutates: true,
        enabled: true,
        ..KitCommand::default()
    }
}

fn read(id: &str, title: &str, description: &str, schema: Value, output: Value) -> KitCommand {
    KitCommand { mutates: false, output_schema: Some(object(output)), ..change(id, title, description, schema) }
}

/// The command acts on the objects `parameter` names, of the types `of`.
fn on(command: KitCommand, parameter: &'static str, of: &'static [(&'static str, &'static [&'static str])]) -> KitCommand {
    KitCommand { targets: Some(parameter), object_types: of, ..command }
}

fn naming(command: KitCommand, objects: &'static [&'static str], of: &'static [(&'static str, &'static [&'static str])]) -> KitCommand {
    KitCommand { objects, object_types: of, ..command }
}

fn answers(command: KitCommand, output: Value) -> KitCommand {
    KitCommand { output_schema: Some(object(output)), ..command }
}

const SECTION: &[(&str, &[&str])] = &[("id", &[types::SECTION])];
const TRACK: &[(&str, &[&str])] = &[("id", &[types::TRACK])];
const TRACK_BEFORE: &[(&str, &[&str])] = &[("id", &[types::TRACK]), ("before", &[types::TRACK])];
const TRACK_RECORDING: &[(&str, &[&str])] = &[("id", &[types::TRACK]), ("recording", &[types::RECORDING])];
const PATTERN: &[(&str, &[&str])] = &[("id", &[types::PATTERN])];
const RECORDING: &[(&str, &[&str])] = &[("id", &[types::RECORDING])];
const ANY: &[&str] =
    &[types::SECTION, types::TRACK, types::EFFECT, types::SEND, types::PATTERN, types::NOTE, types::CLIP, types::AUTOMATION, types::RECORDING];

/// Every command, in the order menus and lists have them.
pub fn commands(can_undo: bool, can_redo: bool) -> Vec<KitCommand> {
    let mut commands = vec![
        KitCommand {
            menu: Some(vec!["Edit".into()]),
            shortcut: Some("Cmd+Z".into()),
            enabled: can_undo,
            ..change(
                "edit.undo",
                "Undo",
                "Takes back the last step of one scope, the person's or the agent's: the caller's own unless `scope` says. Later steps of the other stay.",
                json!({ "scope": scope() }),
            )
        },
        KitCommand {
            menu: Some(vec!["Edit".into()]),
            shortcut: Some("Cmd+Shift+Z".into()),
            enabled: can_redo,
            ..change(
                "edit.redo",
                "Redo",
                "Makes the step again that was last taken back in one scope, the caller's own unless `scope` says.",
                json!({ "scope": scope() }),
            )
        },
    ];
    commands.extend(objects());
    commands.extend(song());
    commands.extend(tracks());
    commands.extend(sounds());
    commands.extend(music());
    commands.extend(reads());
    commands.extend(files());
    commands
}

/// The commands the open document runs itself, not [`crate::run`] or [`crate::read`]: its undo, and
/// what it makes files, pictures and sound of. It also reads the audio file of `recording.add`, which
/// [`crate::recordings::add`] then puts in the song.
pub const OF_THE_DOCUMENT: [&str; 9] =
    ["edit.undo", "edit.redo", "edit.steps", "file.properties", "file.render", "file.export", "file.import", "song.measure", "recording.add"];

fn scope() -> Value {
    choice(&["person", "agent"], "Whose last step: the person's or the agent's")
}

fn files() -> Vec<KitCommand> {
    let menu = || Some(vec!["File".to_owned()]);
    let encoded = |description: &str| need(text(description));
    vec![
        KitCommand {
            menu: menu(),
            ..answers(
                change(
                    "file.properties",
                    "Properties…",
                    "Answers facts about the song (key, tempo, length, how many tracks, patterns and notes) and its name; with `set` gives it another name.",
                    json!({ "set": with(object(json!({ "name": need(text("The song's name, 1 to 200 characters")) })), &[("description", json!("What to change"))]) }),
                ),
                json!({
                    "facts": need(list("The facts, to be shown one below another", json!({ "label": need(text("What it is")), "value": need(text("Its value, as text")) }))),
                    "metadata": need(with(object(json!({ "name": need(text("The song's name")) })), &[("description", json!("What `set` changes"))])),
                }),
            )
        },
        naming(
            read(
                "file.render",
                "Picture",
                "Draws the song as a PNG: its sections, and a row for each track that has clips, with its notes and recordings. `target` draws only a section, a track or a clip, or a pattern's notes as a piano roll.",
                json!({
                    "target": with(object(json!({ "objectId": text("A section, a track, a pattern or a clip (`section:…`), as `target` of a check names it") })), &[("description", json!("What to draw; the whole song without it"))]),
                    "scale": with(number(0.0, 2.0, "How large to draw it, above 0: 1 its own size, 2 twice as fine (1)"), &[]),
                    "maxSize": whole(16, 4_096, "The longest side in pixels; the scale is brought down to fit"),
                }),
                json!({
                    "png": encoded("The picture, base64"),
                    "mimeType": need(text("`image/png`")),
                    "width": need(node("integer", "In pixels")),
                    "height": need(node("integer", "In pixels")),
                    "scale": need(node("number", "How large it is drawn: 1 is its own size")),
                    "start": need(beat("Where in the song, or the pattern, its left edge is")),
                    "duration": need(beat("How much music goes across it")),
                    "tracks": ids("The tracks of its rows, from the top; none for a pattern"),
                }),
            ),
            &["target.objectId"],
            &[("target.objectId", &[types::SECTION, types::TRACK, types::PATTERN, types::CLIP])],
        ),
        KitCommand {
            menu: menu(),
            shortcut: Some("Cmd+Shift+E".into()),
            ..read(
                "file.export",
                "Export…",
                "Answers the song as another file. A `.wav` file is the song as it sounds, with what rings on after its end, and carries its tempos, time signatures and sections, so a film editor cuts to its beats. Refused while the audio file of a recording it plays is missing. A `.mid` file holds the notes that are heard, swing written into them, with tempos, time signatures, key and sections; not the sounds, the recordings and the mix.",
                json!({
                    "format": need(choice(&["wav", "mid"], "The kind of file: `wav`, the sound; `mid`, a Standard MIDI file")),
                    "bitDepth": with(node("integer", "Bits of a sample: 16, 24, or 32 for floating point (24). Formats: wav."), &[("enum", json!([16, 24, 32])), ("default", json!(24))]),
                    "stems": with(flag("A file for each track or submix that plays into the master, as it is before the master: added together they are the song without the master's effects and volume. Formats: wav."), &[("default", json!(false))]),
                }),
                json!({
                    "format": need(text("The kind of file")),
                    "mime": text("Its media type"),
                    "extension": text("Its extension, without the dot"),
                    "name": text("A name for the file"),
                    "base64": text("The file's bytes, base64; a `.wav` file is in `outputs`"),
                    "warnings": ids("What is heard in the song and is not in the file, a sentence each: the recordings, of a `.mid` file; of a `.wav` file what is louder than it holds, and what still sounds 30 seconds after the end"),
                    "outputs": list("The `.wav` files, for the host to take", json!({
                        "id": need(not_a_file(text("Names the file for the host"))),
                        "suggestedName": need(text("A name for the file")),
                        "mime": need(text("Its media type")),
                        "size": need(node("integer", "How many bytes it is")),
                    })),
                }),
            )
        },
        KitCommand {
            menu: menu(),
            ..answers(
                change(
                    "file.import",
                    "Import…",
                    "Adds the tracks of a MIDI file to the song, each with one clip where its notes are. An empty song takes the file's tempos, time signatures, key and markers as well.",
                    json!({
                        "path": text("The MIDI file to read (`.mid`, `.midi`)"),
                        "base64": not_a_file(text("The file's bytes, instead of `path`")),
                        "tempos": flag("Whether to take the file's tempos, time signatures, key and markers in place of the song's (only into a song without clips and sections)"),
                    }),
                ),
                json!({ "tracks": need(ids("The tracks it added")), "sections": need(ids("The sections it added, from the file's markers")) }),
            )
        },
    ]
}

fn objects() -> Vec<KitCommand> {
    let menu = || Some(vec!["Edit".to_owned()]);
    vec![
        KitCommand {
            menu: menu(),
            shortcut: Some("Delete".into()),
            ..on(
                change(
                    "edit.delete",
                    "Delete",
                    "Deletes sections, tracks, clips, patterns, recordings, notes, effects, sends or automations, with what is in them. A section's music stays. A pattern or a recording that is still played is refused, and what plays it is named.",
                    json!({ "ids": need(ids("What to delete, of any kind but the master and an instrument")) }),
                ),
                "ids",
                &[("ids", ANY)],
            )
        },
        KitCommand {
            menu: menu(),
            shortcut: Some("Cmd+D".into()),
            ..answers(
                on(
                    change(
                        "edit.duplicate",
                        "Duplicate",
                        "Makes copies: clips and notes again right after the ones chosen, one section again after itself with all that plays in it, a track or an effect below itself, a pattern as one more pattern. Copied clips and tracks play the same patterns and recordings; clip.makeUnique gives a clip a pattern of its own.",
                        json!({ "ids": need(ids("What to copy: clips, notes, tracks, effects, patterns, or one section")) }),
                    ),
                    "ids",
                    &[("ids", &[types::SECTION, types::TRACK, types::EFFECT, types::PATTERN, types::NOTE, types::CLIP])],
                ),
                json!({ "ids": need(ids("The copies")) }),
            )
        },
        answers(
            change(
                "edit.steps",
                "Several steps",
                "Runs commands one after the other as one step to undo, for a gesture of the editor that needs more than one. When one is refused, those before it are taken back.",
                json!({ "steps": need(list(
                    &format!(
                        "The commands, at most {MAX_STEPS}. In a step's parameters `$0` stands for the id the first step answered, `$1` for the second's"
                    ),
                    json!({
                        "command": need(text("The command")),
                        "params": need(json!({ "type": "object", "description": "Its parameters", "additionalProperties": true })),
                    }),
                )) }),
            ),
            json!({ "results": need(json!({ "type": "array", "description": "What each step answered", "items": { "type": "object", "additionalProperties": true } })) }),
        ),
    ]
}

fn length_answer() -> Value {
    json!({ "duration": need(tick("How long the music is now")), "bars": need(node("integer", "How many bars it begins")) })
}

fn song() -> Vec<KitCommand> {
    let fits = |description: &str| choice(&["fixed", "repeat"], description);
    let phrase = "How long one phrase is: whole bars, and the section is a whole number of them (the section when left out)";
    vec![
        change(
            "song.set",
            "Song settings",
            "Sets the song's key, its swing and the sample rate it is made for. The key is what the song says of itself: no note changes.",
            json!({
                "tonic": or_null(choice(TONICS, "The key's first note")),
                "scale": or_null(choice(SCALES, "The key's scale")),
                "swing": number(0.0, 1.0, "How late every second note of the swing grid plays: 0 is straight, 1 a full triplet"),
                "swingGrid": choice(&["eighth", "sixteenth"], "Which notes swing"),
                "sampleRate": with(node("integer", "44100 or 48000 (for film)"), &[("unit", json!("Hz")), ("enum", json!([44_100, 48_000]))]),
            }),
        ),
        change("song.rename", "Rename song", "Gives the song another name.", json!({ "name": need(text("The name, 1 to 200 characters")) })),
        answers(
            change(
                "song.setTempo",
                "Tempo",
                "Sets all of the song's tempos, in place of those it has. Notes keep their beats, so the song gets longer or shorter in seconds; its new length is answered.",
                json!({ "tempos": need(list("The tempos, the first at 0, in order", json!({
                    "start": need(beat("From where on")),
                    "bpm": need(with(node("number", "Quarter notes a minute"), &[("unit", json!("bpm"))])),
                    "ramp": flag("Goes evenly to the next tempo instead of holding"),
                }))) }),
            ),
            length_answer(),
        ),
        answers(
            change(
                "song.setMeter",
                "Time signature",
                "Sets all of the song's time signatures, in place of those it has; each starts on a bar line of the one before. Refused when a section would no longer lie on bar lines, or its phrases would no longer be whole bars.",
                json!({ "meters": need(list("The time signatures, the first at 0, in order", json!({
                    "start": need(beat("From where on")),
                    "numerator": need(node("integer", "Beats in a bar: the 6 of 6/8")),
                    "denominator": need(node("integer", "What a beat is: the 8 of 6/8")),
                }))) }),
            ),
            length_answer(),
        ),
        answers(
            naming(
                change(
                    "song.fit",
                    "Fit length",
                    "Makes the song as long as asked, to the end of its last section: repeats or drops whole phrases of the sections whose fit is `repeat`, then changes the tempo a little. When that cannot reach it, nothing changes and the nearest lengths are named.",
                    json!({
                        "duration": need(tick("How long the song is to be, without what rings on after it")),
                        "tolerance": tick("How far off it may be (0.02 seconds)"),
                        "tempoChange": with(number(0.0, MAX_TEMPO_CHANGE, "The most the tempo may change (0.03: 3%)"), &[("unit", json!("ratio"))]),
                        "ids": ids("Only these sections may change (`section:…`); all whose fit is `repeat` when left out"),
                    }),
                ),
                &["ids"],
                &[("ids", &[types::SECTION])],
            ),
            json!({
                "duration": need(tick("How long the song is now")),
                "error": need(tick("How far that is from what was asked, below 0 when shorter")),
                "tempoChange": need(with(node("number", "How much faster the tempo is: 0.02 is 2%"), &[("unit", json!("ratio"))])),
                "sections": need(list("The sections that changed", json!({
                    "id": need(text("The section")),
                    "name": need(text("Its name")),
                    "before": need(beat("How long it was")),
                    "after": need(beat("How long it is")),
                }))),
            }),
        ),
        answers(
            change(
                "section.add",
                "Section",
                "Names a stretch of the song (intro, verse, build), from bar line to bar line and beside the other sections. Sections are what song.fit, section.move and a film's cuts work with.",
                json!({
                    "name": need(text("Its name")),
                    "start": need(beat("Where it starts, a bar line")),
                    "duration": need(beat("How long it is, whole bars")),
                    "fit": fits("Whether song.fit may repeat or drop its phrases (fixed)"),
                    "phrase": beat(phrase),
                    "color": color("Its color in the editor"),
                }),
            ),
            json!({ "id": need(text("The section")) }),
        ),
        on(
            change(
                "section.set",
                "Section settings",
                "Changes where a section lies and what song.fit may do with it. The music stays where it is; section.move takes it along.",
                json!({
                    "id": need(text("The section (`section:…`)")),
                    "start": beat("Where it starts, a bar line"),
                    "duration": beat("How long it is, whole bars"),
                    "fit": fits("Whether song.fit may repeat or drop its phrases"),
                    "phrase": or_null(beat(phrase)),
                    "color": or_null(color("Its color in the editor")),
                }),
            ),
            "id",
            SECTION,
        ),
        on(
            change(
                "section.rename",
                "Rename section",
                "Gives a section another name.",
                json!({ "id": need(text("The section (`section:…`)")), "name": need(text("The name, 1 to 200 characters")) }),
            ),
            "id",
            SECTION,
        ),
        KitCommand {
            objects: &["before"],
            ..answers(
                on(
                    change(
                        "section.move",
                        "Move section",
                        "Moves a section with all that plays in it, its tempo and its automation, before another section or to the end; what lay between moves up. A clip that crosses an edge is cut there.",
                        json!({ "id": need(text("The section (`section:…`)")), "before": text("The section it goes before (`section:…`); after the last one when left out") }),
                    ),
                    "id",
                    &[("id", &[types::SECTION]), ("before", &[types::SECTION])],
                ),
                json!({ "start": need(beat("Where it starts now")) }),
            )
        },
    ]
}

fn tracks() -> Vec<KitCommand> {
    vec![
        answers(
            naming(
                change(
                    "track.add",
                    "Track",
                    "Adds a track: one that plays patterns with an instrument, one that plays recordings, or a submix that other tracks play into or are sent to.",
                    json!({
                        "name": need(text("Its name")),
                        "kind": choice(&["instrument", "audio", "submix"], "What it is: `instrument` plays patterns, `audio` plays recordings (instrument)"),
                        "instrument": with(
                            object(json!({
                                "kind": need(kinds(Family::Instrument, "Which instrument; preset.list describes them")),
                                "preset": text("One of its presets, as preset.list lists them: what its parameters start from"),
                                "params": params("Its parameters by name, as preset.list lists them; others keep their own value"),
                                "recording": text("What a `sampler` plays, required for it (`recording:…`)"),
                            })),
                            &[("description", json!("The instrument, required for a track of kind instrument"))],
                        ),
                        "before": text("The track it goes before (`track:…`); before the master when left out"),
                        "output": not_a_file(text("The submix it plays into (`track:…`); the master when left out")),
                        "volume": decibels("Its volume (0)"),
                        "pan": number(-1.0, 1.0, "From -1, left, to 1, right (0)"),
                        "color": color("Its color in the editor"),
                    }),
                ),
                &["before", "output", "instrument.recording"],
                &[("before", &[types::TRACK]), ("output", &[types::TRACK]), ("instrument.recording", &[types::RECORDING])],
            ),
            json!({ "id": need(text("The track")), "instrument": text("Its instrument, for automation.set; none on a track of another kind") }),
        ),
        KitCommand {
            objects: &["output"],
            ..on(
                change(
                    "track.set",
                    "Mixer",
                    "Sets a track's volume, pan, mute, solo, color and what it plays into.",
                    json!({
                        "id": need(text("The track (`track:…`), the master included")),
                        "volume": decibels("Its volume"),
                        "pan": number(-1.0, 1.0, "From -1, left, to 1, right"),
                        "muted": flag("Not heard"),
                        "solo": flag("Heard alone, with the other tracks that are solo"),
                        "output": not_a_file(text("The submix it plays into, or the master (`track:…`)")),
                        "color": or_null(color("Its color in the editor")),
                    }),
                ),
                "id",
                &[("id", &[types::TRACK]), ("output", &[types::TRACK])],
            )
        },
        on(
            change(
                "track.rename",
                "Rename track",
                "Gives a track another name.",
                json!({ "id": need(text("The track (`track:…`)")), "name": need(text("The name, 1 to 200 characters")) }),
            ),
            "id",
            TRACK,
        ),
        KitCommand {
            objects: &["before"],
            ..on(
                change(
                    "track.move",
                    "Move track",
                    "Moves a track to another place in the list. What is heard stays the same.",
                    json!({ "id": need(text("The track (`track:…`)")), "before": text("The track it goes before (`track:…`); before the master when left out") }),
                ),
                "id",
                TRACK_BEFORE,
            )
        },
    ]
}

fn sounds() -> Vec<KitCommand> {
    let instrument_params = "Parameters by name, as preset.list lists them; null puts one back to its own value";
    let effect_params = "Parameters by name, as preset.list lists them";
    vec![
        KitCommand {
            objects: &["recording"],
            ..answers(
                on(
                    change(
                        "instrument.change",
                        "Change instrument",
                        "Puts another instrument, or another preset of the same one, in place of a track's. The notes stay; the old instrument's automation goes with it.",
                        json!({
                            "id": need(text("The track (`track:…`)")),
                            "kind": need(kinds(Family::Instrument, "Which instrument; preset.list describes them")),
                            "preset": text("One of its presets, as preset.list lists them; the instrument's own values when left out"),
                            "params": params(instrument_params),
                            "recording": text("What a `sampler` plays, required for it (`recording:…`)"),
                        }),
                    ),
                    "id",
                    TRACK_RECORDING,
                ),
                json!({
                    "id": need(text("The new instrument, for automation.set")),
                    "notesOutOfRange": need(node("integer", "How many of the track's notes it is not made for: a drum there is not, or a pitch outside its range")),
                }),
            )
        },
        KitCommand {
            objects: &["recording"],
            ..on(
                change(
                    "instrument.set",
                    "Instrument parameters",
                    "Sets some parameters of the instrument a track plays, or what its sampler plays; the others stay as they are.",
                    json!({
                        "id": need(text("The track (`track:…`)")),
                        "params": params(instrument_params),
                        "recording": text("What its `sampler` plays (`recording:…`)"),
                    }),
                ),
                "id",
                TRACK_RECORDING,
            )
        },
        KitCommand {
            objects: &["before"],
            keywords: all(Family::Effect).iter().map(|sound| sound.name.to_owned()).collect(),
            ..answers(
                on(
                    change(
                        "effect.apply",
                        "Add effect",
                        "Adds an effect to a track, a submix or the master, after its other effects or before one of them. Sound goes through them in order.",
                        json!({
                            "id": need(text("The track (`track:…`)")),
                            "effect": need(object(json!({
                                "kind": need(kinds(Family::Effect, "Which effect; preset.list describes them")),
                                "enabled": flag("Whether it works (true)"),
                                "mix": number(0.0, 1.0, "How much of what comes out went through it (1)"),
                                "params": params(effect_params),
                            }))),
                            "before": text("The effect of the track it goes before (`effect:…`); last when left out"),
                        }),
                    ),
                    "id",
                    &[("id", &[types::TRACK]), ("before", &[types::EFFECT])],
                ),
                json!({ "id": need(text("The effect")) }),
            )
        },
        on(
            change(
                "effect.set",
                "Effect parameters",
                "Turns an effect on or off, sets how much of it is mixed in, and some of its parameters.",
                json!({
                    "id": need(text("The effect (`effect:…`)")),
                    "enabled": flag("Whether it works"),
                    "mix": number(0.0, 1.0, "How much of what comes out went through it"),
                    "params": params(instrument_params),
                }),
            ),
            "id",
            &[("id", &[types::EFFECT])],
        ),
        KitCommand {
            objects: &["before"],
            ..on(
                change(
                    "effect.move",
                    "Move effect",
                    "Moves an effect to another place among its track's effects, which changes the order sound goes through them.",
                    json!({ "id": need(text("The effect (`effect:…`)")), "before": text("The effect of the same track it goes before (`effect:…`); last when left out") }),
                ),
                "id",
                &[("id", &[types::EFFECT]), ("before", &[types::EFFECT])],
            )
        },
        answers(
            naming(
                change(
                    "send.add",
                    "Send",
                    "Sends a part of a track to a submix as well, for a reverb or a delay that several tracks share. Refused when sound would go in a circle.",
                    json!({
                        "track": need(text("The track that is sent (`track:…`)")),
                        "submix": need(text("Where to (`track:…` of kind submix)")),
                        "level": decibels("How much (0)"),
                        "preFader": flag("Taken before the track's volume and pan"),
                    }),
                ),
                &["track", "submix"],
                &[("track", &[types::TRACK]), ("submix", &[types::TRACK])],
            ),
            json!({ "id": need(text("The send")) }),
        ),
        KitCommand {
            objects: &["submix"],
            ..on(
                change(
                    "send.set",
                    "Send level",
                    "Sets how much a send sends, where to, and whether it is taken before the fader.",
                    json!({
                        "id": need(text("The send (`send:…`)")),
                        "submix": text("Where to (`track:…` of kind submix)"),
                        "level": decibels("How much"),
                        "preFader": flag("Taken before the track's volume and pan"),
                    }),
                ),
                "id",
                &[("id", &[types::SEND]), ("submix", &[types::TRACK])],
            )
        },
        answers(
            on(
                change(
                    "automation.set",
                    "Automation",
                    "Makes a value change over the song: a track's volume or pan, a send's level, an effect's mix, or a parameter of an instrument or an effect. Writes all its keys, in place of those it has; an empty list takes the automation away.",
                    json!({
                        "id": need(text("What has the value: the track (`track:…`) for `volume` and `pan`, the send (`send:…`) for `level`, the effect (`effect:…`) for `mix` and its parameters, the instrument (`instrument:…`, not its track) for its parameters: track.add answers that id as `instrument`, instrument.change as `id`")),
                        "param": need(text("Which: `volume`, `pan`, `level`, `mix` (0 to 1: how much of the effect is heard), or a parameter preset.list lists for the instrument or the effect")),
                        "keys": need(keys()),
                    }),
                ),
                "id",
                &[("id", &[types::TRACK, types::SEND, types::EFFECT, types::INSTRUMENT])],
            ),
            json!({ "id": text("The automation; none when it was taken away") }),
        ),
    ]
}

fn clip_members() -> Vec<(&'static str, Value)> {
    vec![
        ("sourceIn", beat("How far into the pattern or the recording it begins")),
        ("gain", decibels("Louder or softer than the track")),
        ("fadeIn", beat("How long it takes to come in; both fades together are no longer than the clip")),
        ("fadeOut", beat("How long it takes to go out")),
        ("muted", flag("Kept but not heard")),
    ]
}

fn music() -> Vec<KitCommand> {
    let added = format!("The notes, at most {MAX_ADDED} in one command");
    vec![
        answers(
            change(
                "pattern.add",
                "Pattern",
                "Makes a pattern: notes that clips play, once or over and over. It is heard when clip.add puts it on a track.",
                json!({
                    "name": need(text("Its name")),
                    "duration": need(beat("How long it is before it repeats: 4 is a bar of 4/4")),
                    "swing": number(0.0, 1.0, "Its own swing (the song's when left out)"),
                    "notes": note(&added, false),
                }),
            ),
            json!({ "id": need(text("The pattern")), "notes": need(ids("The notes, in the order they were given")) }),
        ),
        on(
            change(
                "pattern.set",
                "Pattern settings",
                "Sets how long a pattern is before it repeats, and its own swing. Notes past its end are kept but not heard.",
                json!({
                    "id": need(text("The pattern (`pattern:…`)")),
                    "duration": beat("How long it is before it repeats"),
                    "swing": or_null(number(0.0, 1.0, "Its own swing; null for the song's")),
                }),
            ),
            "id",
            PATTERN,
        ),
        on(
            change(
                "pattern.rename",
                "Rename pattern",
                "Gives a pattern another name.",
                json!({ "id": need(text("The pattern (`pattern:…`)")), "name": need(text("The name, 1 to 200 characters")) }),
            ),
            "id",
            PATTERN,
        ),
        answers(
            naming(
                change(
                    "note.add",
                    "Add notes",
                    "Adds notes to a pattern; every clip that plays it plays them. All are added or, when one is wrong, none.",
                    json!({ "pattern": need(text("The pattern (`pattern:…`)")), "notes": need(note(&added, false)) }),
                ),
                &["pattern"],
                &[("pattern", &[types::PATTERN])],
            ),
            json!({ "ids": need(ids("The notes, in the order they were given")) }),
        ),
        naming(
            change(
                "note.set",
                "Change notes",
                "Sets values of notes, each its own; what is left out stays. To move many by the same distance use note.move.",
                json!({ "notes": need(note("The notes and what changes in each", true)) }),
            ),
            &["notes[].id"],
            &[("notes[].id", &[types::NOTE])],
        ),
        on(
            change(
                "note.move",
                "Move notes",
                "Moves notes earlier or later and transposes them, all by the same distance. Refused when one would leave its pattern or the range of pitches.",
                json!({
                    "ids": need(ids("The notes (`note:…`)")),
                    "startBy": beat("How much later, below 0 for earlier"),
                    "pitchBy": with(whole(-127, 127, "How much higher, below 0 for lower: 12 is an octave"), &[("unit", json!("semitone"))]),
                }),
            ),
            "ids",
            &[("ids", &[types::NOTE])],
        ),
        answers(
            naming(
                change(
                    "note.quantize",
                    "Quantize",
                    "Moves the starts of notes to, or toward, the nearest line of a grid; their ends too when asked. Give a pattern for all its notes, or the notes.",
                    json!({
                        "pattern": text("The pattern whose notes all move (`pattern:…`)"),
                        "ids": ids("Or these notes (`note:…`)"),
                        "grid": beat("The grid (0.25: sixteenths)"),
                        "strength": number(0.0, 1.0, "How far toward the line: 1 is onto it (1)"),
                        "ends": flag("Ends move to the grid too (false)"),
                    }),
                ),
                &["pattern", "ids"],
                &[("pattern", &[types::PATTERN]), ("ids", &[types::NOTE])],
            ),
            json!({ "changed": need(node("integer", "How many notes changed")) }),
        ),
        answers(
            naming(
                change(
                    "note.humanize",
                    "Vary timing and velocity",
                    "Moves the starts of notes a little beside where they are, and makes them a little louder or softer, as hands play them. The same seed does the same to the same notes; run on its own result it moves them again. Give a pattern for all its notes, or the notes.",
                    json!({
                        "pattern": text("The pattern whose notes all change (`pattern:…`)"),
                        "ids": ids("Or these notes (`note:…`)"),
                        "time": beat("The most a start moves, either way (1/64 of a quarter note); at most a third of the way to the next note of its pitch"),
                        "velocity": number(0.0, 1.0, "The most a velocity changes, either way (0.1)"),
                        "seed": need(whole(0, MAX_SEED, "Any whole number: another one varies the notes another way")),
                    }),
                ),
                &["pattern", "ids"],
                &[("pattern", &[types::PATTERN]), ("ids", &[types::NOTE])],
            ),
            json!({ "changed": need(node("integer", "How many notes changed")) }),
        ),
        answers(
            change(
                "recording.add",
                "Recording",
                "Adds an audio file to the song (WAV, MP3, AAC, FLAC, Ogg, AIFF and others), at most 30 minutes long. It is heard when clip.add puts it on a track of kind audio, or when a sampler plays it. A file the song has already is not added again. Give the file as `path`, as `data` or, when the host keeps it already, as `asset`.",
                json!({
                    "name": need(text("Its name")),
                    "path": text("The audio file to read"),
                    "data": not_a_file(text("The file's bytes, base64, instead of `path`")),
                    "mimeType": text("Its media type, such as `audio/wav`, with `data`"),
                    "asset": asset("The file as the host keeps it, instead of its bytes"),
                }),
            ),
            json!({
                "id": need(text("The recording")),
                "duration": need(tick("How long it sounds")),
                "added": need(flag("False when the song had this file already: `id` is the recording it has")),
            }),
        ),
        on(
            change(
                "recording.rename",
                "Rename recording",
                "Gives a recording another name.",
                json!({ "id": need(text("The recording (`recording:…`)")), "name": need(text("The name, 1 to 200 characters")) }),
            ),
            "id",
            RECORDING,
        ),
        answers(
            naming(
                change(
                    "clip.add",
                    "Clip",
                    "Puts a pattern on a track of kind instrument, or a recording on one of kind audio, to play from a place in the song. Longer than the pattern, it repeats it. A recording plays once, at its own speed whatever the tempo is. Clips of one track do not overlap.",
                    with(
                        json!({
                            "track": need(text("The track (`track:…`)")),
                            "pattern": text("What it plays on a track of kind instrument (`pattern:…`)"),
                            "recording": text("What it plays on a track of kind audio (`recording:…`)"),
                            "start": need(beat("Where in the song it starts")),
                            "duration": beat("How long it plays (the pattern's length, or to the end of the recording)"),
                        }),
                        &clip_members(),
                    ),
                ),
                &["track", "pattern", "recording"],
                &[("track", &[types::TRACK]), ("pattern", &[types::PATTERN]), ("recording", &[types::RECORDING])],
            ),
            json!({ "id": need(text("The clip")) }),
        ),
        KitCommand {
            objects: &["pattern", "recording"],
            ..on(
                change(
                    "clip.set",
                    "Clip settings",
                    "Changes one clip: where it plays, how long, which pattern or recording, its gain and fades. To move several together, or to another track, use clip.move.",
                    with(
                        json!({
                            "id": need(text("The clip (`clip:…`)")),
                            "pattern": text("What it plays on a track of kind instrument (`pattern:…`)"),
                            "recording": text("What it plays on a track of kind audio (`recording:…`)"),
                            "start": beat("Where in the song it starts"),
                            "duration": beat("How long it plays"),
                        }),
                        &clip_members(),
                    ),
                ),
                "id",
                &[("id", &[types::CLIP]), ("pattern", &[types::PATTERN]), ("recording", &[types::RECORDING])],
            )
        },
        KitCommand {
            objects: &["track"],
            ..on(
                change(
                    "clip.move",
                    "Move clips",
                    "Moves clips earlier or later, all by the same distance, and to another track of the same kind when one is named. A clip of a recording begins at the same moment of it as before, also where the tempo is another. Refused when one would lie over another clip.",
                    json!({
                        "ids": need(ids("The clips (`clip:…`)")),
                        "startBy": beat("How much later, below 0 for earlier"),
                        "track": text("The track they go to (`track:…`); each its own when left out"),
                    }),
                ),
                "ids",
                &[("ids", &[types::CLIP]), ("track", &[types::TRACK])],
            )
        },
        answers(
            on(
                change(
                    "clip.split",
                    "Split clip",
                    "Cuts a clip in two at a place in the song. Together they sound as it did: a note held over the cut and a fade that is cut go on in the second. Each can then be moved, muted or trimmed, and ends its own notes and fades from then on.",
                    json!({ "id": need(text("The clip (`clip:…`)")), "time": need(beat("Where in the song to cut, inside the clip")) }),
                ),
                "id",
                &[("id", &[types::CLIP])],
            ),
            json!({ "ids": need(ids("The two clips, in order")) }),
        ),
        answers(
            on(
                change(
                    "clip.makeUnique",
                    "Make unique",
                    "Gives a clip a pattern of its own, a copy of the one it shares, so that its notes can change while the other clips stay as they are. For clips of patterns.",
                    json!({ "id": need(text("The clip (`clip:…`)")) }),
                ),
                "id",
                &[("id", &[types::CLIP])],
            ),
            json!({ "pattern": need(text("The pattern it plays now")) }),
        ),
    ]
}

fn keys() -> Value {
    list(
        "The values over time, in order",
        json!({
            "time": need(beat("When, from the start of the song")),
            "value": need(node("number", "The value then, in the parameter's own unit")),
            "easing": json!({
                "description": "How it goes to the next key: `hold`, or the curve [x1, y1, x2, y2]; a straight line when left out",
                "oneOf": [{ "type": "string", "enum": ["hold"] }, { "type": "array", "items": { "type": "number" } }],
            }),
        }),
    )
}

fn automations() -> Value {
    list(
        "What changes over time in it, as automation.set writes it",
        json!({ "id": need(text("The automation")), "param": need(text("Which value")), "keys": need(keys()) }),
    )
}

fn sound_answer(own: Value) -> Value {
    let shared = json!({
            "kind": need(text("What commands call it")),
            "name": need(text("Its name")),
            "params": list("Its parameters, when `kind` asks for it", json!({
                "param": need(text("What commands call it")),
                "name": need(text("Its name")),
                "minimum": need(node("number", "The least")),
                "maximum": need(node("number", "The most")),
                "default": need(node("number", "Its value when none is set")),
                "unit": text("The unit it is in"),
                "choices": ids("What the values 0, 1, 2, … stand for"),
            })),
    });
    let members = [shared, own].into_iter().filter_map(|members| members.as_object().cloned()).flatten().collect::<Map<_, _>>();
    list("What there is of this family", Value::Object(members))
}

fn ratio(description: &str) -> Value {
    with(node("number", description), &[("unit", json!("ratio"))])
}

/// What is measured of a sound; what there is none of is left out.
fn measured(own: Value) -> Value {
    let shared = json!({
        "loudness": with(node("number", "How loud it is as a whole (ITU-R BS.1770): music for a film is about -16"), &[("unit", json!("LUFS"))]),
        "truePeak": with(node("number", "Its highest level: above 0 a file, or what plays it, cuts it off"), &[("unit", json!("dBTP"))]),
        "bands": with(object(json!({
            "low": need(ratio("Below 250 Hz")),
            "middle": need(ratio("From 250 Hz to 4 kHz")),
            "high": need(ratio("Above 4 kHz")),
        })), &[("description", json!("How its energy is spread, together 1"))]),
        "stereoWidth": ratio("How much of its energy differs between left and right: 0 is mono"),
        "correlation": node("number", "How alike left and right are: 1 the same, 0 nothing in common, below 0 they cancel each other in mono"),
    });
    [shared, own].into_iter().filter_map(|members| members.as_object().cloned()).flatten().collect::<Map<_, _>>().into()
}

fn instrument_answer() -> Value {
    sound_answer(json!({
        "lowest": node("integer", "The lowest pitch it is made for"),
        "highest": node("integer", "The highest pitch it is made for"),
        "recorded": node("boolean", "true when it plays recordings of a real one; the others compute their sound"),
        "drums": list("For drums, when `kind` asks for them: which one each pitch plays; other pitches are silent", json!({
            "pitch": need(node("integer", "The pitch of the note")),
            "name": need(text("The drum")),
        })),
        "presets": need(list("Sets of parameters to start from; the first is the instrument's own values", json!({
            "preset": need(text("What commands call it")),
            "name": text("Its name, when `kind` asks for the instrument"),
            "params": params("The parameters it sets, when `kind` asks for the instrument"),
            "heardAfter": tick("How long after its start a note that begins a phrase has half the loudness it holds, about, when `kind` asks for the instrument; left out when it is heard at once"),
        }))),
    }))
}

fn reads() -> Vec<KitCommand> {
    vec![
        KitCommand {
            objects: &["id"],
            ..on(
                read(
                    "pattern.get",
                    "Read notes",
                    "Answers the notes of a pattern, in the order they start, a page at a time. Read them here before changing notes: file.inspect only counts them.",
                    json!({
                        "id": need(text("The pattern (`pattern:…`)")),
                        "start": beat("Only notes that start here or later in the pattern"),
                        "duration": beat("Only notes that start within this stretch from `start`"),
                        "offset": with(node("integer", "How many to pass over: `nextOffset` of the page before (0)"), &[("minimum", json!(0))]),
                        "limit": whole(1, MAX_READ as i64, &format!("The most to answer ({MAX_READ})")),
                    }),
                    json!({
                        "id": need(text("The pattern")),
                        "name": need(text("Its name")),
                        "duration": need(beat("How long it is before it repeats")),
                        "total": need(node("integer", "How many notes there are in the stretch asked for")),
                        "notes": need(note("The notes of this page", true)),
                        "nextOffset": node("integer", "Where the next page starts; none on the last"),
                    }),
                ),
                "id",
                PATTERN,
            )
        },
        read(
            "preset.list",
            "Instruments and effects",
            "Answers the instruments and effects there are, an instrument with its presets. With `kind`, that one with its parameters, their ranges and what they are when not set, what its presets set, and the drums it has.",
            json!({
                "family": choice(&["instrument", "effect"], "Only these (both)"),
                "kind": text("Only this one, such as `subtractive` or `reverb`, with its parameters"),
            }),
            json!({ "instruments": instrument_answer(), "effects": sound_answer(json!({})) }),
        ),
        naming(
            read(
                "song.measure",
                "Measure",
                "Renders the song and answers numbers for its sound: of the whole mix, each section and each track. They tell what is technically wrong (too loud, too soft, one track over all others, silence), not whether it sounds good.",
                json!({
                    "start": tick("Only from here on; from the start when left out"),
                    "duration": tick("Only this much from `start`; to where the last sound has died away when left out"),
                    "ids": ids("Only these tracks and sections (`track:…`, `section:…`); all of them when left out"),
                }),
                measured(json!({
                    "start": need(tick("Where what was measured starts")),
                    "duration": need(tick("How long it is")),
                    "tail": need(tick("How long the song sounds on after its end")),
                    "silences": need(list("Where nothing is heard for a second or more", json!({ "start": need(tick("From where on")), "duration": need(tick("How long")) }))),
                    "sections": need(list("The mix in each section", measured(json!({ "id": need(text("The section")), "name": need(text("Its name")) })))),
                    "tracks": need(list("Each track alone, after its volume and pan; a submix with all that plays into it", measured(json!({
                        "id": need(text("The track")),
                        "name": need(text("Its name")),
                        "energyShare": ratio("How much energy it has, of all that plays into the master: the tracks that do add up to 1; one that plays into a submix is told before that submix's effects and volume"),
                        "voices": node("integer", "The most notes it plays at once, those that ring on among them"),
                        "voicesStolen": node("integer", "How many notes ended early because its instrument plays no more at once"),
                    })))),
                })),
            ),
            &["ids"],
            &[("ids", &[types::SECTION, types::TRACK])],
        ),
        read(
            "file.inspect",
            "Inspect",
            "Answers the song's structure: its tempos and time signatures, sections, tracks with instruments, effects, sends and clips, its patterns with how many notes each has, and its recordings.",
            json!({}),
            inspect(),
        ),
    ]
}

fn inspect() -> Value {
    json!({
        "name": need(text("The song's name")),
        "tonic": text("The key's first note"),
        "scale": text("The key's scale"),
        "swing": need(node("number", "How late every second note of the swing grid plays, 0 to 1")),
        "swingGrid": need(text("Which notes swing")),
        "sampleRate": need(with(node("integer", "The sample rate it is made for"), &[("unit", json!("Hz"))])),
        "end": need(beat("Where the music ends, without what rings on")),
        "duration": need(tick("The same as a time of the clock")),
        "bars": need(node("integer", "How many bars it begins")),
        "tempos": need(list("Its tempos", json!({ "start": need(beat("From where on")), "bpm": need(node("number", "Quarter notes a minute")), "ramp": flag("Goes evenly to the next") }))),
        "meters": need(list("Its time signatures", json!({ "start": need(beat("From where on")), "numerator": need(node("integer", "Beats in a bar")), "denominator": need(node("integer", "What a beat is")) }))),
        "sections": need(list("Its sections, in order", json!({
            "id": need(text("The section")),
            "name": need(text("Its name")),
            "start": need(beat("Where it starts")),
            "duration": need(beat("How long it is")),
            "bar": need(node("integer", "The bar it starts with, counted from 1")),
            "time": need(tick("When it starts by the clock")),
            "fit": need(text("What song.fit may do with it: `repeat` or `fixed`")),
            "phrase": beat("How long its phrases are"),
        }))),
        "tracks": need(list("Its tracks, the master last", json!({
            "id": need(text("The track")),
            "name": need(text("Its name")),
            "kind": need(text("`instrument`, `audio`, `submix` or `master`")),
            "volume": need(decibels("Its volume")),
            "pan": need(node("number", "From -1, left, to 1, right")),
            "muted": flag("Not heard"),
            "solo": flag("Heard alone"),
            "output": text("The submix it plays into; the master when absent"),
            "instrument": object(json!({
                "id": need(text("The instrument, for automation.set")),
                "kind": need(text("Which instrument")),
                "preset": text("The preset it came from"),
                "recording": text("What a `sampler` plays"),
                "params": params("The parameters that are set"),
                "automations": automations(),
            })),
            "effects": list("Its effects, in the order sound goes through them", json!({
                "id": need(text("The effect")),
                "kind": need(text("Which effect")),
                "enabled": need(flag("Whether it works")),
                "mix": need(node("number", "How much of it is mixed in, 0 to 1")),
                "params": params("The parameters that are set"),
                "automations": automations(),
            })),
            "sends": list("Where parts of it are sent", json!({
                "id": need(text("The send")),
                "submix": text("Where to"),
                "level": need(decibels("How much")),
                "preFader": flag("Taken before the fader"),
                "automations": automations(),
            })),
            "automations": automations(),
            "clips": list("What it plays, in order", with(json!({
                "id": need(text("The clip")),
                "start": need(beat("Where in the song it starts")),
                "duration": need(beat("How long it plays")),
                "pattern": text("What it plays, on a track of kind `instrument`"),
                "recording": text("What it plays, on a track of kind `audio`"),
            }), &clip_members())),
        }))),
        "patterns": need(list("Its patterns; pattern.get reads their notes", json!({
            "id": need(text("The pattern")),
            "name": need(text("Its name")),
            "duration": need(beat("How long it is before it repeats")),
            "swing": node("number", "Its own swing"),
            "notes": need(node("integer", "How many notes it has")),
            "lowest": node("integer", "Its lowest pitch"),
            "highest": node("integer", "Its highest pitch"),
            "clips": need(node("integer", "How many clips play it")),
        }))),
        "recordings": need(list("Its recordings: audio files that clips and samplers play", json!({
            "id": need(text("The recording")),
            "name": need(text("Its name")),
            "asset": need(asset("The file, which the host keeps or the song's file carries")),
            "duration": need(tick("How long it sounds")),
            "clips": need(node("integer", "How many clips play it")),
            "samplers": need(node("integer", "How many samplers play it")),
            "missing": flag("Its audio file is not there, so it is not heard"),
        }))),
    })
}
