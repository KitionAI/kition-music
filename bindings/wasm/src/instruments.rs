//! The recordings of the instruments that play recordings of their own ([`InstrumentInfo::recorded`]): an
//! audio file for each, and where in it the soft and hard notes of every few pitches are. They belong to
//! the kit and not to a song, whose file only names the instrument: a program has them with it, and a page
//! hands over those a song plays ([`give_instrument`]).
//!
//! [`InstrumentInfo::recorded`]: kition_media_music::synth::InstrumentInfo::recorded

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use kition_media_music::synth::{Sound, Zone, instrument_info};
use kition_media_playback::audio::decode_within;
use serde_json::Value;

use crate::files::invalid;

/// The most seconds the file of an instrument sounds.
const LONGEST: f64 = 600.0;
/// The sample rate the zones are counted at, whatever the one of the song is.
const RATE: u32 = 48_000;

/// One recording, as the file beside the audio file tells it.
fn zone(told: &Value) -> Option<Zone> {
    let number = |told: &Value| told.as_f64().map(|number| number as f32);
    let sample = |told: &Value| told.as_u64().and_then(|sample| u32::try_from(sample).ok());
    let again = match told.get("loop") {
        None | Some(Value::Null) => None,
        Some(told) => Some((sample(told.get(0)?)?, sample(told.get(1)?)?)),
    };
    let pitch = match told.get("pitch") {
        None | Some(Value::Null) => None,
        Some(told) => Some(u8::try_from(told.as_u64()?).ok()?),
    };
    Some(Zone {
        root: number(told.get("root")?)?,
        velocity: number(told.get("velocity")?)?,
        start: sample(told.get("start")?)?,
        end: sample(told.get("end")?)?,
        again,
        gain: number(told.get("gain")?)?,
        pitch,
    })
}

struct Instrument {
    zones: Vec<Zone>,
    bytes: Arc<Vec<u8>>,
    /// At the sample rate it was last asked for.
    sound: Option<(u32, Result<Arc<Sound>, String>)>,
}

/// Those that are here, by their kind: the same for every song.
static HERE: Mutex<BTreeMap<&'static str, Instrument>> = Mutex::new(BTreeMap::new());

fn here() -> MutexGuard<'static, BTreeMap<&'static str, Instrument>> {
    HERE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Takes the recordings of the instrument `kind`: `zones` as JSON, and the audio file.
///
/// # Errors
///
/// When there is no such instrument, or `zones` cannot be read. An audio file that cannot be read is found
/// when it is first played.
pub fn give_instrument(kind: &str, zones: &str, bytes: Vec<u8>) -> Result<(), String> {
    let info =
        instrument_info(kind).filter(|info| info.recorded).ok_or_else(|| invalid(format!("{kind:?} is no instrument with recordings of its own")))?;
    let unread = || invalid(format!("the recordings of {kind} cannot be read"));
    let told: Value = serde_json::from_str(zones).map_err(|_| unread())?;
    let zones: Option<Vec<Zone>> = told.get("zones").and_then(Value::as_array).ok_or_else(unread)?.iter().map(zone).collect();
    let zones = zones.filter(|zones| !zones.is_empty()).ok_or_else(unread)?;
    here().insert(info.id, Instrument { zones, bytes: Arc::new(bytes), sound: None });
    Ok(())
}

/// Whether the recordings of an instrument are here.
pub(crate) fn has(kind: &str) -> bool {
    here().contains_key(kind)
}

/// How many samples there are to decode before an instrument is heard at `rate`.
pub(crate) fn waiting(kind: &str, rate: u32) -> u64 {
    let here = here();
    let waits = here.get(kind).filter(|own| own.sound.as_ref().is_none_or(|(at, _)| *at != rate));
    waits.and_then(|own| own.zones.iter().map(|zone| u64::from(zone.end)).max()).unwrap_or(0) * u64::from(rate) / u64::from(RATE)
}

/// The recordings of an instrument as sound at `rate`; `None` when they are not here.
pub(crate) fn sound(kind: &str, rate: u32) -> Option<Result<Arc<Sound>, String>> {
    let mut here = here();
    let own = here.get_mut(kind)?;
    if own.sound.as_ref().is_none_or(|(at, _)| *at != rate) {
        // Not at two rates at a time.
        own.sound = None;
        own.sound = Some((
            rate,
            decode(&own.bytes, &own.zones, rate).map_err(|why| format!("unavailable: the recordings of {kind} cannot be played: {why}")),
        ));
    }
    own.sound.as_ref().map(|(_, sound)| sound.clone())
}

/// A recording as the player of a page takes it (`music_sound_zones`).
pub(crate) fn numbers(zone: &Zone) -> [f64; 8] {
    let (from, to) = zone.again.unwrap_or_default();
    let [root, velocity, gain] = [zone.root, zone.velocity, zone.gain].map(f64::from);
    [root, velocity, zone.start.into(), zone.end.into(), from.into(), to.into(), gain, zone.pitch.map_or(-1.0, f64::from)]
}

fn decode(bytes: &Arc<Vec<u8>>, zones: &[Zone], rate: u32) -> Result<Arc<Sound>, String> {
    let pcm = decode_within(bytes, LONGEST).map_err(|error| error.to_string())?;
    let sound = Sound::of(&pcm.samples, usize::from(pcm.channels).max(1), pcm.rate, rate).ok_or("there is not the memory for them")?;
    Ok(Arc::new(sound.with_zones(zones.to_vec(), RATE, rate).ok_or("a recording is not within its file")?))
}
