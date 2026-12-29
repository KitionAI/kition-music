//! What `web/public/player/worklet.js` calls to play the open song on the browser's audio thread, which
//! cannot reach the editor's engine: the player of Kition Base as a module of its own. The engine's
//! `playPlan` makes what it plays, from the same score an export renders.

pub use kition_media_music_worklet::*;
