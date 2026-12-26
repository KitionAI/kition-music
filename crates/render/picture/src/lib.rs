//! Pictures of a song, in whole pixels and flat colors: its arrangement (sections above, a row for
//! each track, its clips with their notes, and a bar as long as a recording sounds), and a pattern's
//! notes as a piano roll. They show where things are; names and values are in what `file.inspect` and
//! `pattern.get` answer.

use kition_kit::kdm::ObjectId;
use kition_kit::raster::Frame;
use kition_music_kdm::{BEATS_PER_QUARTER, MusicMap, Pattern, SongModel, Track};
use kition_music_model::{play, recordings};

/// The longest side of a picture.
pub const MAX_SIDE: i64 = 4_096;
/// The narrowest piano roll.
const MIN_WIDTH: i64 = 640;
/// Pixels a quarter note takes, when there is room.
const QUARTER: i64 = 16;
/// The strip of sections above the tracks.
pub const HEAD: i64 = 24;
const ROW: i64 = 48;

type Color = [u8; 3];
const PAPER: Color = [255, 255, 255];
const LANE: Color = [246, 246, 248];
const BAR: Color = [222, 222, 228];
const BEAT: Color = [238, 238, 242];
const BLACK_KEY: Color = [236, 236, 241];
const SECTION: [Color; 2] = [[196, 200, 212], [214, 217, 226]];
const MUTED: Color = [176, 176, 184];
const HUES: [Color; 8] =
    [[84, 118, 214], [38, 150, 124], [204, 112, 52], [160, 88, 190], [196, 74, 104], [92, 140, 56], [52, 142, 180], [150, 116, 52]];

/// A picture: RGBA, every pixel opaque.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Picture {
    fn new(width: i64, height: i64) -> Picture {
        let (width, height) = (width.clamp(1, MAX_SIDE), height.clamp(1, MAX_SIDE));
        let mut picture = Picture { width: width as u32, height: height as u32, rgba: vec![255; (width * height * 4) as usize] };
        picture.fill(0, 0, width, height, PAPER);
        picture
    }

    /// Fills the box from (`x0`, `y0`) up to (`x1`, `y1`), as far as it is in the picture.
    fn fill(&mut self, x0: i64, y0: i64, x1: i64, y1: i64, color: Color) {
        let (width, height) = (i64::from(self.width), i64::from(self.height));
        let (x0, x1) = (x0.clamp(0, width) as usize, x1.clamp(0, width) as usize);
        let row = self.width as usize * 4;
        let rows = self.rgba.chunks_exact_mut(row).take(y1.clamp(0, height) as usize).skip(y0.clamp(0, height) as usize);
        for pixels in rows {
            let [red, green, blue] = color;
            for pixel in pixels.get_mut(x0 * 4..x1.max(x0) * 4).unwrap_or_default().as_chunks_mut::<4>().0 {
                *pixel = [red, green, blue, 255];
            }
        }
    }

    pub fn frame(&self) -> Frame<'_> {
        Frame { rgba: &self.rgba, width: self.width, height: self.height }
    }

    /// The picture as a PNG file, at most `most` pixels on its longest side, with its size.
    ///
    /// # Errors
    ///
    /// When the encoder refuses it, which a picture of this module gives no reason for.
    pub fn png(&self, most: u32) -> Result<(Vec<u8>, u32, u32), String> {
        let longest = self.width.max(self.height);
        let most = most.clamp(1, longest);
        let side = |side: u32| ((u64::from(side) * u64::from(most)).div_ceil(u64::from(longest)) as u32).max(1);
        let (width, height) = (side(self.width), side(self.height));
        let pixels = kition_kit::raster::render_area(self.frame(), 0, 0, self.width as i32, self.height as i32, width, height);
        let rgb: Vec<u8> = pixels.as_chunks::<4>().0.iter().flat_map(|[red, green, blue, _]| [*red, *green, *blue]).collect();
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|error| error.to_string())?;
        writer.write_image_data(&rgb).map_err(|error| error.to_string())?;
        writer.finish().map_err(|error| error.to_string())?;
        Ok((out, width, height))
    }
}

/// How much larger than its own size a picture is drawn, as its longest side then and now.
#[derive(Clone, Copy)]
struct Size {
    side: i64,
    own: i64,
}

impl Size {
    /// For a picture of `width` by `height` that is to have `side` pixels on its longest side. It is
    /// never drawn smaller than its own size: [`Picture::png`] makes it smaller.
    fn new(width: i64, height: i64, side: i64) -> Size {
        let own = width.max(height).max(1);
        Size { side: side.min(MAX_SIDE).max(own), own }
    }

    /// `own` pixels of the picture at its own size.
    fn px(self, own: i64) -> i64 {
        (own * self.side + self.own / 2).div_euclid(self.own)
    }
}

/// Where a stretch of music lies across a picture.
#[derive(Clone, Copy)]
struct Across {
    from: i64,
    /// Beat units, and the pixels they take.
    length: i64,
    width: i64,
    /// The pixels they take at the picture's own size: what is drawn depends on it, not on `width`.
    own: i64,
    /// How wide a line is.
    line: i64,
}

impl Across {
    fn new(from: i64, to: i64) -> Across {
        let length = (to - from).max(1);
        let width = ((length * QUARTER + BEATS_PER_QUARTER - 1) / BEATS_PER_QUARTER).clamp(1, MAX_SIDE);
        Across { from, length, width, own: width, line: 1 }
    }

    /// The same music across `own` pixels, drawn at `size`.
    fn sized(self, own: i64, size: Size) -> Across {
        Across { width: size.px(own), own, line: size.px(1), ..self }
    }

    fn x(self, at: i64) -> i64 {
        ((i128::from(at - self.from) * i128::from(self.width)).div_euclid(i128::from(self.length))) as i64
    }

    /// Lines at the bars, and at the beats when they are not too close.
    fn grid(self, picture: &mut Picture, map: &MusicMap, y0: i64, y1: i64) {
        let to = self.from + self.length;
        let mut last = i64::MIN;
        for (at, meter) in map.meters.iter().enumerate() {
            let start = meter.start.units();
            let end = map.meters.get(at + 1).map_or(to, |next| next.start.units()).min(to);
            let size = meter.bar().max(1);
            let beats = i64::from(meter.numerator.max(1));
            let first = if start >= self.from { 0 } else { (self.from - start) / size };
            let mut line = start + first * size;
            // Bars of less than 3 pixels are drawn as every second, fourth, … of them.
            let mut step = 1;
            while step * size * self.own / self.length < 3 && step < 1 << 40 {
                step *= 2;
            }
            while line < end {
                if size * self.own / self.length >= 8 * beats {
                    for beat in 1..beats {
                        let x = self.x(line + size * beat / beats);
                        picture.fill(x, y0, x + self.line, y1, BEAT);
                    }
                }
                let x = self.x(line);
                if x > last {
                    picture.fill(x, y0, x + self.line, y1, BAR);
                    last = x;
                }
                line += size * step;
            }
        }
    }
}

fn hue(track: &Track, at: usize) -> Color {
    let own = track.color.as_ref().and_then(|color| color.get("rgb")).and_then(|rgb| rgb.as_str()).and_then(|text| {
        let value = u32::from_str_radix(text.strip_prefix('#').filter(|text| text.len() == 6)?, 16).ok()?;
        let [_, red, green, blue] = value.to_be_bytes();
        Some([red, green, blue])
    });
    own.or_else(|| HUES.get(at % HUES.len()).copied()).unwrap_or(MUTED)
}

/// `color`, mixed with white: `part` of 8 of it is left.
fn light(color: Color, part: u16) -> Color {
    color.map(|value| ((u16::from(value) * part + 255 * (8 - part)) / 8) as u8)
}

/// A picture of the arrangement, and what it shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Arrangement {
    pub picture: Picture,
    /// Where in the song the left edge is, and how much music goes across, in beat units.
    pub start: i64,
    pub duration: i64,
    /// The tracks of the rows, from the top.
    pub tracks: Vec<ObjectId>,
}

/// The whole song, from its start to its end.
pub fn arrangement(model: &SongModel) -> Arrangement {
    // A song without music is shown as sixteen bars.
    let end = match model.end().units() {
        0 => 16 * 4 * BEATS_PER_QUARTER,
        end => end,
    };
    view(model, 0, end, None)
}

/// The song from `start` to `end`: its sections above, and the clips of each track that has any (of
/// `only`, when it is given) with their notes, higher ones higher, and a bar for as long as the
/// recording of a clip sounds.
pub fn view(model: &SongModel, start: i64, end: i64, only: Option<&ObjectId>) -> Arrangement {
    view_at(model, start, end, only, 0)
}

/// [`view`] drawn with `side` pixels on its longest side, when that is more than its own size: lines
/// and notes lie where they are to that finer pixel. At most [`MAX_SIDE`].
pub fn view_at(model: &SongModel, start: i64, end: i64, only: Option<&ObjectId>, side: u32) -> Arrangement {
    let across = Across::new(start, end);
    let tracks: Vec<(usize, &Track)> = model
        .tracks
        .iter()
        .filter(|track| track.kind.has_clips())
        .enumerate()
        .filter(|(_, track)| only.is_none_or(|only| track.id == *only))
        .collect();
    let rows = tracks.len().max(1) as i64;
    let row = if only.is_some() { 4 * ROW } else { ROW.min((MAX_SIDE - HEAD) / rows).max(1) };
    let own_height = (HEAD + rows * row).min(MAX_SIDE);
    let size = Size::new(across.width, own_height, i64::from(side));
    let px = |own: i64| size.px(own);
    let across = across.sized(across.width, size);
    let height = px(own_height);
    let mut picture = Picture::new(across.width, height);
    let heard = play::heard(model);
    for at in (0..rows).step_by(2) {
        picture.fill(0, px(HEAD + at * row), across.width, px(HEAD + (at + 1) * row), LANE);
    }
    across.grid(&mut picture, &model.map, px(HEAD), height);
    let line = across.line;
    let timing = model.map.timing().ok();
    for (at, section) in model.sections.iter().enumerate() {
        let (x0, x1) = (across.x(section.start.units()), across.x(section.start.units() + section.duration.units()));
        let color = SECTION.get(at % SECTION.len()).copied().unwrap_or(MUTED);
        picture.fill(x0, px(2), (x1 - line).max(x0 + line), px(HEAD - 4), color);
    }
    for (at, (place, track)) in tracks.iter().enumerate() {
        let color = if heard.get(&track.id) == Some(&true) { hue(track, *place) } else { MUTED };
        let (top, bottom) = (px(HEAD + at as i64 * row + 1), px(HEAD + (at as i64 + 1) * row - 1));
        for clip in &track.clips {
            let (x0, x1) = (across.x(clip.start.units()), across.x(clip.start.units() + clip.duration.units()));
            let color = if clip.muted { MUTED } else { color };
            picture.fill(x0, top, (x1 - line).max(x0 + line), bottom, light(color, 2));
            picture.fill(x0, top, (x1 - line).max(x0 + line), (top + px(2)).min(bottom), color);
            let recording = clip.recording.as_ref().and_then(|id| model.recording(id));
            let over = recording.zip(timing.as_ref());
            let over = over.and_then(|(own, timing)| recordings::end_of(timing, clip.start.units(), clip.source_in.units(), own.duration).ok());
            if let Some(over) = over.filter(|over| *over > clip.start.units()) {
                let (middle, half) = ((top + bottom) / 2, ((bottom - top) / 6).max(1));
                picture.fill(x0, middle - half, across.x(over).min(x1 - line).max(x0 + line), middle + half, color);
            }
        }
        // A track that plays too much to draw shows its clips alone.
        let notes = play::played(model, track).unwrap_or_default();
        let (low, high) = notes.iter().fold((127, 0), |(low, high), note| (low.min(note.pitch), high.max(note.pitch)));
        let (room, steps) = ((bottom - top - px(6)).max(1), i64::from(high.saturating_sub(low)) + 1);
        for note in &notes {
            let y = top + px(4) + i64::from(high - note.pitch) * room / steps;
            let x0 = across.x(note.start);
            picture.fill(x0, y, across.x(note.end).max(x0 + line), (y + (room / steps).clamp(1, px(6))).min(bottom), color);
        }
    }
    Arrangement { picture, start, duration: across.length, tracks: tracks.into_iter().map(|(_, track)| track.id.clone()).collect() }
}

/// A pattern's notes: time across, pitches up, a line at every beat, black keys' rows darker.
pub fn roll(model: &SongModel, pattern: &Pattern) -> Picture {
    roll_at(model, pattern, 0)
}

/// [`roll`] drawn with `side` pixels on its longest side, when that is more than its own size.
pub fn roll_at(model: &SongModel, pattern: &Pattern, side: u32) -> Picture {
    let end = pattern.duration.units();
    let across = Across::new(0, end);
    let own_width = (across.width * 3).clamp(MIN_WIDTH, MAX_SIDE);
    let pitches = || pattern.notes.iter().map(|note| i64::from(note.pitch));
    let low = (pitches().min().unwrap_or(60) - 2).max(0);
    let high = (pitches().max().unwrap_or(71) + 2).min(127);
    let row = (MAX_SIDE / (high - low + 1)).min(10);
    let own_height = (high - low + 1) * row;
    let size = Size::new(own_width, own_height, i64::from(side));
    let px = |own: i64| size.px(own);
    let across = across.sized(own_width, size);
    let line = across.line;
    let mut picture = Picture::new(across.width, px(own_height));
    let height = i64::from(picture.height);
    for pitch in low..=high {
        let (top, bottom) = (px((high - pitch) * row), px((high - pitch + 1) * row));
        if matches!(pitch % 12, 1 | 3 | 6 | 8 | 10) {
            picture.fill(0, top, across.width, bottom, BLACK_KEY);
        }
        if pitch % 12 == 0 {
            picture.fill(0, bottom - line, across.width, bottom, BAR);
        }
    }
    across.grid(&mut picture, &model.map, 0, height);
    for note in &pattern.notes {
        let y = (high - i64::from(note.pitch)) * row;
        let x0 = across.x(note.start.units());
        let x1 = across.x(note.start.units() + note.duration.units());
        let loud = 3 + (note.velocity * 5.0).round().clamp(0.0, 5.0) as u16;
        let color = if note.muted { MUTED } else { light(HUES.first().copied().unwrap_or(MUTED), loud) };
        picture.fill(x0, px(y + 1), (x1 - line).max(x0 + line), px(y + row - 1), color);
    }
    picture
}
