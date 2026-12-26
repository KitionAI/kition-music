//! How many notes and clips a song holds: what every command keeps to, and a batch of plain writes too.

use kition_kit::kdm::Tx;
use kition_music_kdm::{SongModel, root_id};

use crate::clips::{MAX_CLIPS, check_count};
use crate::notes::{MAX_NOTES, too_many_notes};
use crate::params::Result;

/// The notes of all patterns and the clips of all tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    pub notes: usize,
    pub clips: usize,
}

impl Counts {
    pub fn of(model: &SongModel) -> Counts {
        Counts {
            notes: model.patterns().iter().map(|pattern| pattern.notes.len()).sum(),
            clips: model.tracks.iter().map(|track| track.clips.len()).sum(),
        }
    }

    /// What there is once `tx` is written.
    fn after(tx: &Tx<'_>) -> Result<Counts> {
        let all = |owners: &str, field: &str| -> Result<usize> {
            let owners = tx.list_items(&root_id(), owners)?;
            owners.iter().filter(|owner| tx.exists(owner)).map(|owner| Ok(tx.list_items(owner, field)?.len())).sum()
        };
        Ok(Counts { notes: all("patterns", "notes")?, clips: all("tracks", "clips")? })
    }

    /// Refuses `tx` when it adds notes or clips beyond the most a song has. A song that has more than the
    /// most already, as `self` says, takes any other write.
    pub fn check(self, tx: &Tx<'_>) -> Result<()> {
        let after = Counts::after(tx)?;
        if after.notes > MAX_NOTES.max(self.notes) {
            return Err(too_many_notes(after.notes));
        }
        if after.clips > MAX_CLIPS.max(self.clips) { check_count(after.clips) } else { Ok(()) }
    }
}
