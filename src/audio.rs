//! Audio playback and voice-message recording.
//!
//! Input and output devices are opened on demand and released when idle.

use std::collections::HashMap;
use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rodio::Source;
use rodio::buffer::SamplesBuffer;

use crate::backend::Waker;
use crate::voice;

/// Maximum recording length. The phone uses a shorter limit.
const LONGEST_RECORDING: Duration = Duration::from_secs(15 * 60);

fn mono() -> NonZero<u16> {
    NonZero::<u16>::MIN
}

fn rate() -> NonZero<u32> {
    NonZero::new(voice::RATE).expect("48 kHz is not zero")
}

/// Opens the default output device for playback.
///
/// rodio reports the sink's drop through `stderr` by default. A desktop launch
/// can have that closed: ZapFastest inherits `stderr` from whatever started it,
/// and that process can exit while ZapFastest runs on. Rust ignores `SIGPIPE`, so
/// the next write there fails with `Broken pipe` and the print macro panics,
/// which aborts the whole app in a release build. Keep it off, and report
/// failures of our own through the log instead.
pub struct Output {
    sink: rodio::MixerDeviceSink,
    device: Option<rodio::cpal::DeviceId>,
    failed: Arc<AtomicBool>,
    checked: Instant,
    preferred: Option<String>,
    notice: Option<String>,
    fallback: bool,
}

impl Output {
    pub fn mixer(&self) -> &rodio::mixer::Mixer {
        self.sink.mixer()
    }

    /// Active playback already has a clock. Check routing at most once per
    /// second on that clock, without adding an idle repaint timer.
    pub fn route_changed(&mut self) -> bool {
        use rodio::cpal::traits::DeviceTrait;
        if self.failed.load(Ordering::Acquire) {
            return true;
        }
        if self.checked.elapsed() < Duration::from_secs(1) {
            return false;
        }
        self.checked = Instant::now();
        let current = selected_output(if self.fallback {
            None
        } else {
            self.preferred.as_deref()
        })
        .and_then(|device| device.id().ok());
        current != self.device
    }
}

fn selected_output(preferred: Option<&str>) -> Option<rodio::cpal::Device> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    let host = rodio::cpal::default_host();
    preferred
        .and_then(|name| {
            host.output_devices().ok()?.find(|device| {
                device
                    .description()
                    .is_ok_and(|description| description.name() == name)
            })
        })
        .or_else(|| host.default_output_device())
}

pub fn open_output() -> Result<Output, rodio::DeviceSinkError> {
    open_output_on(None)
}

pub fn open_output_on(preferred: Option<&str>) -> Result<Output, rodio::DeviceSinkError> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    let host = rodio::cpal::default_host();
    let selected = preferred.and_then(|name| {
        host.output_devices().ok()?.find(|device| {
            device
                .description()
                .is_ok_and(|description| description.name() == name)
        })
    });
    let missing = preferred.is_some() && selected.is_none();
    let device = selected
        .or_else(|| host.default_output_device())
        .ok_or(rodio::DeviceSinkError::NoDevice)?;
    let open = |device: rodio::cpal::Device| {
        let id = device.id().ok();
        let failed = Arc::new(AtomicBool::new(false));
        let report = failed.clone();
        let mut sink = rodio::DeviceSinkBuilder::from_device(device)?
            .with_error_callback(move |_| {
                report.store(true, Ordering::Release);
            })
            .open_stream()?;
        sink.log_on_drop(false);
        Ok::<_, rodio::DeviceSinkError>(Output {
            sink,
            device: id,
            failed,
            checked: Instant::now(),
            preferred: preferred.map(str::to_owned),
            notice: None,
            fallback: false,
        })
    };
    let mut output = match open(device) {
        Ok(output) => output,
        Err(error) if preferred.is_some() => {
            let Some(device) = host.default_output_device() else {
                return Err(error);
            };
            let mut output = open(device)?;
            output.fallback = true;
            output.notice=Some("The selected audio output could not open. Playback uses the system default; choose an output in Settings.".into());
            output
        }
        Err(error) => return Err(error),
    };
    if missing {
        output.notice=Some("The selected audio output is unavailable. Playback uses the system default; choose an output in Settings.".into());
    }
    Ok(output)
}

impl Output {
    pub fn matches_preference(&self, preferred: Option<&str>) -> bool {
        self.preferred.as_deref() == preferred
    }
    pub fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Loading,
    Playing,
    Paused,
}

/// Playback state for one message.
#[derive(Clone, Copy, Debug)]
pub struct Status {
    pub state: State,
    pub position: Duration,
    pub total: Duration,
}

impl Status {
    const IDLE: Self = Self {
        state: State::Idle,
        position: Duration::ZERO,
        total: Duration::ZERO,
    };
}

/// Playback speeds, in ascending order, matching the phone.
pub const SPEEDS: [f32; 5] = [1.0, 1.25, 1.5, 1.75, 2.0];

/// Speeds the speed chip cycles through, as on the phone. The others are
/// chosen from the message menu.
pub const CYCLED_SPEEDS: [f32; 3] = [1.0, 1.5, 2.0];

/// The speed after `speed` when the chip is clicked: the next faster cycled
/// speed, wrapping from 2x back to 1x.
pub fn next_cycled_speed(speed: f32) -> f32 {
    CYCLED_SPEEDS
        .into_iter()
        .find(|&candidate| candidate > speed)
        .unwrap_or(CYCLED_SPEEDS[0])
}

/// The supported speed nearest to `speed`; non-finite speeds give 1x.
pub fn supported_speed(speed: f32) -> f32 {
    if !speed.is_finite() {
        return SPEEDS[0];
    }
    SPEEDS
        .into_iter()
        .min_by(|a, b| (a - speed).abs().total_cmp(&(b - speed).abs()))
        .unwrap_or(SPEEDS[0])
}

/// Label for a playback speed, like `1x`, `1.25x`, or `1.5x`.
pub fn speed_label(speed: f32) -> String {
    if speed.fract() == 0.0 {
        format!("{}x", speed as i32)
    } else {
        // Keep both decimals for 1.25 and 1.75; drop the trailing zero on 1.5.
        let text = format!("{speed:.2}");
        let text = text.trim_end_matches('0').trim_end_matches('.');
        format!("{text}x")
    }
}

type Decoded = Arc<Mutex<Option<Result<Vec<f32>, String>>>>;

/// Plays one clip at a time through the default output device.
pub struct Player {
    waker: Waker,
    output: Option<(Output, rodio::Player)>,
    loaded: Option<Loaded>,
    decoding: Option<Decoding>,
    /// Playback speed applied to the current clip and to later ones.
    speed: f32,
    /// Time-compressed copies of the loaded clip, one per speed already
    /// built, dropped when the clip changes.
    stretches: Vec<(f32, Arc<Vec<f32>>)>,
    /// Compression being built for the loaded message.
    stretching: Option<Stretching>,
    /// Generated waveforms for clips that did not include one.
    bars: HashMap<String, Vec<u8>>,
    /// Message whose clip just played to its end, waiting to be taken.
    finished: Option<String>,
    output_device: Option<String>,
    notice: Option<String>,
}

struct Loaded {
    message: String,
    /// The decoded clip; empty once playback is done (see `len`).
    samples: Arc<Vec<f32>>,
    /// Length of the decoded clip in samples, kept after `samples` is freed
    /// so the finished clip still reports its duration.
    len: usize,
    /// Samples queued in the sink: the clip itself or its compression.
    buffer: Arc<Vec<f32>>,
    /// Speed the queued buffer represents; 1 plays the clip as recorded.
    factor: f32,
    /// Restart position in the clip's own timeline.
    base: Duration,
    paused: bool,
    done: bool,
}

struct Stretching {
    factor: f32,
    slot: StretchedSlot,
    /// Set when this job is replaced or the clip changes, so the worker
    /// stops instead of piling up behind the next one.
    cancelled: Arc<AtomicBool>,
}

impl Drop for Stretching {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

type StretchedSlot = Arc<Mutex<Option<Arc<Vec<f32>>>>>;

struct Decoding {
    message: String,
    /// Requested start position after decoding, from 0 to 1.
    start: f32,
    slot: Decoded,
}

impl Player {
    pub fn new(waker: Waker) -> Self {
        Self {
            waker,
            output: None,
            loaded: None,
            decoding: None,
            speed: SPEEDS[0],
            stretches: Vec::new(),
            stretching: None,
            bars: HashMap::new(),
            finished: None,
            output_device: None,
            notice: None,
        }
    }

    pub fn set_output_device(&mut self, device: Option<String>) {
        self.output_device = device;
    }
    pub fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    /// Current playback speed multiplier.
    pub fn speed(&self) -> f32 {
        self.speed
    }

    /// Sets the playback speed for the clip playing now and for later ones.
    ///
    /// Speeds above 1x play a time-compressed copy of the clip, once it has
    /// been built, so the voice keeps its pitch. Until then playback
    /// continues at the speed already queued. Any other speed, such as a
    /// hand-edited setting, snaps to the nearest one in [`SPEEDS`], so a speed
    /// control always shows it. Returns the speed that applies.
    pub fn set_speed(&mut self, speed: f32) -> f32 {
        self.speed = supported_speed(speed);
        self.apply_speed();
        self.ensure_stretch();
        self.speed
    }

    /// Whether `message` is still playing at an earlier speed while the
    /// compression for the chosen one builds.
    pub fn preparing_speed(&self, message: &str) -> bool {
        self.loaded.as_ref().is_some_and(|loaded| {
            loaded.message == message && !loaded.done && loaded.factor != self.speed
        })
    }

    /// The samples that play at `speed` and the speed they represent: the
    /// clip itself at 1x, its compression once built, and otherwise whatever
    /// is queued, so a speed still building does not drop playback to 1x.
    fn buffer_for(
        loaded: &Loaded,
        stretches: &[(f32, Arc<Vec<f32>>)],
        speed: f32,
    ) -> (Arc<Vec<f32>>, f32) {
        if speed <= 1.0 {
            return (Arc::clone(&loaded.samples), 1.0);
        }
        match stretches.iter().find(|(factor, _)| *factor == speed) {
            Some((factor, compressed)) => (Arc::clone(compressed), *factor),
            None => (Arc::clone(&loaded.buffer), loaded.factor),
        }
    }

    /// Restarts playback on the buffer for the current speed, keeping the
    /// position, when it differs from what is queued.
    fn apply_speed(&mut self) {
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        let (wanted, factor) = Self::buffer_for(loaded, &self.stretches, self.speed);
        if self.output.is_none() {
            // A paused clip can change speed without reopening the device.
            if let Some(loaded) = self.loaded.as_mut() {
                loaded.buffer = wanted;
                loaded.factor = factor;
            }
            return;
        }
        if Arc::ptr_eq(&wanted, &loaded.buffer) {
            return;
        }
        let total = clip_length(loaded.len);
        let fraction = if total > Duration::ZERO {
            (self.status(&loaded.message).position.as_secs_f64() / total.as_secs_f64()) as f32
        } else {
            0.0
        }
        .clamp(0.0, 1.0);
        let paused = loaded.paused;
        if self.restart(fraction).is_ok() && paused {
            if let Some((_, sink)) = &self.output {
                sink.pause();
            }
            if let Some(loaded) = self.loaded.as_mut() {
                loaded.paused = true;
            }
        }
    }

    /// Builds the compression for the current speed in the background, if it
    /// is still missing. Replacing an outstanding job cancels it, and so does
    /// going back to 1x, which needs none.
    fn ensure_stretch(&mut self) {
        let factor = self.speed;
        if factor <= 1.0 {
            self.stretching = None;
            return;
        }
        if self.stretches.iter().any(|(built, _)| *built == factor)
            || self
                .stretching
                .as_ref()
                .is_some_and(|job| job.factor == factor)
        {
            return;
        }
        let Some(loaded) = &self.loaded else {
            return;
        };
        if loaded.done {
            // The decoded clip was freed when it ended; a replay decodes anew.
            return;
        }
        let samples = Arc::clone(&loaded.samples);
        let waker = self.waker.clone();
        let slot: StretchedSlot = Default::default();
        let cancelled = Arc::new(AtomicBool::new(false));
        let thread_slot = Arc::clone(&slot);
        let thread_cancelled = Arc::clone(&cancelled);
        let spawned = std::thread::Builder::new()
            .name("voice-stretch".to_owned())
            .spawn(move || {
                let Some(compressed) =
                    crate::timestretch::speed_up_unless(&samples, factor, &thread_cancelled)
                else {
                    return;
                };
                *thread_slot.lock().unwrap_or_else(|p| p.into_inner()) = Some(Arc::new(compressed));
                waker.wake();
            });
        if spawned.is_ok() {
            self.stretching = Some(Stretching {
                factor,
                slot,
                cancelled,
            });
        }
    }

    /// Plays or pauses a message. Finished clips restart; new clips decode first.
    pub fn toggle(&mut self, message: &str, path: &Path) -> Result<(), String> {
        match self.loaded.as_mut() {
            Some(loaded) if loaded.message == message => {
                if loaded.done {
                    // Its samples were freed at the end: decode again.
                    return self.load(message, path, 0.0);
                }
                if self.output.is_none() {
                    // Paused clips release their player so the shared device
                    // can sleep. Reopen it at the remembered position.
                    let position = loaded.base;
                    return self.restart_at(position);
                }
                if let Some((_, sink)) = &self.output {
                    sink.pause();
                    loaded.base = (loaded.base + sink.get_pos().mul_f32(loaded.factor))
                        .min(clip_length(loaded.len));
                    loaded.paused = true;
                }
                // A paused rodio player still produces silence forever and
                // keeps the mixer busy, preventing the device from idling.
                self.output = None;
                Ok(())
            }
            _ => self.load(message, path, 0.0),
        }
    }

    /// Seeks to a fraction from 0 to 1 and starts playback.
    pub fn seek(&mut self, message: &str, path: &Path, fraction: f32) -> Result<(), String> {
        match &self.loaded {
            Some(loaded) if loaded.message == message && !loaded.done => self.restart(fraction),
            _ => self.load(message, path, fraction),
        }
    }

    /// Clears the loaded clip and releases the output device.
    pub fn stop(&mut self) {
        self.output = None;
        self.loaded = None;
        self.decoding = None;
        self.stretches.clear();
        self.stretching = None;
        // A clip the reader stopped is not one that played to its end.
        self.finished = None;
    }

    /// The message of the clip in the player, until it ends.
    pub fn current(&self) -> Option<&str> {
        self.loaded
            .as_ref()
            .filter(|loaded| !loaded.done)
            .map(|loaded| loaded.message.as_str())
    }

    /// Plays or pauses the clip in the player, whichever chat is on screen.
    pub fn toggle_current(&mut self) -> Result<(), String> {
        match self.current().map(str::to_owned) {
            // Holding the clip, `toggle` never reads the path.
            Some(message) => self.toggle(&message, Path::new("")),
            None => Ok(()),
        }
    }

    /// Holds a paused clip of `message`, without a sound device.
    #[cfg(any(test, feature = "demo"))]
    pub fn hold_paused(&mut self, message: &str) {
        let samples = Arc::new(vec![0.0; 48_000 * 4]);
        self.loaded = Some(Loaded {
            message: message.to_owned(),
            len: samples.len(),
            buffer: samples.clone(),
            samples,
            factor: 1.0,
            base: Duration::from_secs(1),
            paused: true,
            done: false,
        });
    }

    /// Takes the message whose clip just played to its end, once. The app uses
    /// it to carry on with the next unplayed voice message.
    pub fn take_finished(&mut self) -> Option<String> {
        self.finished.take()
    }

    /// Whether audio is currently playing.
    pub fn is_playing(&self) -> bool {
        self.decoding.is_some()
            || self
                .loaded
                .as_ref()
                .is_some_and(|loaded| !loaded.paused && !loaded.done)
    }

    pub fn status(&self, message: &str) -> Status {
        if let Some(decoding) = &self.decoding
            && decoding.message == message
        {
            return Status {
                state: State::Loading,
                ..Status::IDLE
            };
        }
        match &self.loaded {
            Some(loaded) if loaded.message == message => {
                let total = clip_length(loaded.len);
                if loaded.done {
                    return Status {
                        state: State::Idle,
                        position: Duration::ZERO,
                        total,
                    };
                }
                let position = self
                    .output
                    .as_ref()
                    .map(|(_, sink)| loaded.base + sink.get_pos().mul_f32(loaded.factor))
                    .unwrap_or(loaded.base)
                    .min(total);
                Status {
                    state: if loaded.paused {
                        State::Paused
                    } else {
                        State::Playing
                    },
                    position,
                    total,
                }
            }
            _ => Status::IDLE,
        }
    }

    /// Generated waveform for a decoded clip.
    pub fn bars(&self, message: &str) -> Option<&[u8]> {
        self.bars.get(message).map(Vec::as_slice)
    }

    /// Handles completed decodes and finished playback once per frame.
    pub fn poll(&mut self) -> Result<(), String> {
        let decoded = self.decoding.as_ref().and_then(|decoding| {
            decoding
                .slot
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .take()
        });
        if let Some(result) = decoded {
            let Decoding { message, start, .. } = self.decoding.take().expect("just seen");
            let samples = result?;
            if samples.is_empty() {
                return Err("The clip is empty".to_owned());
            }
            let samples = Arc::new(samples);
            self.bars
                .entry(message.clone())
                .or_insert_with(|| voice::waveform(&samples));
            self.loaded = Some(Loaded {
                message,
                len: samples.len(),
                buffer: Arc::clone(&samples),
                factor: 1.0,
                samples,
                base: Duration::ZERO,
                paused: false,
                done: false,
            });
            self.restart(start)?;
            self.ensure_stretch();
        }
        let compressed = self
            .stretching
            .as_ref()
            .and_then(|job| job.slot.lock().unwrap_or_else(|p| p.into_inner()).take());
        if let Some(samples) = compressed {
            let factor = self.stretching.take().expect("just seen").factor;
            self.stretches.push((factor, samples));
            self.apply_speed();
            // The speed may have moved on while this compression built.
            self.ensure_stretch();
        }
        if self.output.as_mut().is_some_and(|(output, _)| {
            !output.matches_preference(self.output_device.as_deref()) || output.route_changed()
        }) {
            let status = self
                .loaded
                .as_ref()
                .map(|loaded| self.status(&loaded.message));
            self.output = None;
            if let Some(status) = status {
                let fraction = if status.total.is_zero() {
                    0.0
                } else {
                    status.position.as_secs_f32() / status.total.as_secs_f32()
                };
                if let Err(error) = self.restart(fraction) {
                    if let Some(loaded) = self.loaded.as_mut() {
                        loaded.paused = true;
                        loaded.base = status.position;
                    }
                    return Err(error);
                }
                if status.state == State::Paused {
                    if let Some((_, sink)) = self.output.as_ref() {
                        sink.pause();
                    }
                    if let Some(loaded) = self.loaded.as_mut() {
                        loaded.paused = true;
                    }
                }
            }
        }
        let ended = match (&mut self.loaded, &self.output) {
            (Some(loaded), Some((_, sink))) if !loaded.done && !loaded.paused && sink.empty() => {
                loaded.done = true;
                true
            }
            _ => false,
        };
        if ended {
            // Release the device after playback ends.
            self.output = None;
            self.finished = self.loaded.as_ref().map(|loaded| loaded.message.clone());
            // Free the decoded clip and its compressions; a replay decodes
            // again instead of holding minutes of samples while idle.
            if let Some(loaded) = self.loaded.as_mut() {
                let empty = Arc::new(Vec::new());
                loaded.samples = Arc::clone(&empty);
                loaded.buffer = empty;
                loaded.factor = 1.0;
            }
            self.stretches = Vec::new();
            self.stretching = None;
        }
        Ok(())
    }

    fn load(&mut self, message: &str, path: &Path, start: f32) -> Result<(), String> {
        self.stop();
        let slot: Decoded = Default::default();
        let path = path.to_owned();
        let waker = self.waker.clone();
        let thread_slot = Arc::clone(&slot);
        let spawned = std::thread::Builder::new()
            .name("voice-decode".to_owned())
            .spawn(move || {
                // Convert decoder panics to load errors so malformed audio
                // never aborts the process.
                let result =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| decode_file(&path)))
                        .unwrap_or_else(|_| Err("Could not decode the audio".to_owned()));
                *thread_slot.lock().unwrap_or_else(|p| p.into_inner()) = Some(result);
                waker.wake();
            });
        if let Err(error) = spawned {
            return Err(format!("Could not decode audio: {error}"));
        }
        self.decoding = Some(Decoding {
            message: message.to_owned(),
            start,
            slot,
        });
        Ok(())
    }

    /// Plays the loaded clip from a fraction from 0 to 1.
    fn restart(&mut self, fraction: f32) -> Result<(), String> {
        let Some(loaded) = self.loaded.as_ref() else {
            return Ok(());
        };
        let fraction = if fraction.is_finite() {
            fraction.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let position = clip_length(loaded.len).mul_f64(f64::from(fraction));
        self.restart_at(position)
    }

    /// Resume from the saved clock without a lossy f32 fraction round trip.
    fn restart_at(&mut self, position: Duration) -> Result<(), String> {
        let Some(loaded) = self.loaded.as_mut() else {
            return Ok(());
        };
        // The sink always plays at 1x: running it faster sharpens the voice,
        // so speeds above 1x queue a time-compressed copy of the clip.
        let (buffer, factor) = Self::buffer_for(loaded, &self.stretches, self.speed);
        let total = clip_length(loaded.len);
        let position = position.min(total);
        let offset = sample_offset(position, factor, buffer.len());
        if self.output.is_none() {
            let mut device = open_output_on(self.output_device.as_deref()).map_err(|_| {
                "Could not open sound output. Choose an output in Settings and resume playback."
                    .to_owned()
            })?;
            self.notice = device.take_notice();
            let sink = rodio::Player::connect_new(device.mixer());
            self.output = Some((device, sink));
        }
        let (_, sink) = self.output.as_ref().expect("just opened");
        sink.clear();
        sink.append(SamplesBuffer::new(
            mono(),
            rate(),
            buffer[offset..].to_vec(),
        ));
        sink.play();
        loaded.buffer = buffer;
        loaded.factor = factor;
        loaded.base = position;
        loaded.paused = false;
        loaded.done = false;
        Ok(())
    }
}

fn clip_length(samples: usize) -> Duration {
    Duration::from_secs_f64(samples as f64 / f64::from(voice::RATE))
}

/// A resumed clip's sample, rounded down to the preceding sample at its speed.
fn sample_offset(position: Duration, factor: f32, length: usize) -> usize {
    ((position.as_secs_f64() * f64::from(voice::RATE) / f64::from(factor)) as usize).min(length)
}

/// Decodes a file to mono 48 kHz samples. OGG/Opus uses `voice`; other
/// supported formats stream through rodio without buffering the whole file.
fn decode_file(path: &Path) -> Result<Vec<f32>, String> {
    use std::io::Read as _;
    let mut magic = [0u8; 4];
    let is_ogg = {
        let mut file = std::fs::File::open(path)
            .map_err(|error| format!("Could not read the audio: {error}"))?;
        file.read_exact(&mut magic).is_ok() && &magic == b"OggS"
    };
    if is_ogg {
        let size = std::fs::metadata(path)
            .map_err(|error| format!("Could not read the audio: {error}"))?
            .len();
        if size <= crate::model::ATTACHMENT_DOWNLOAD_LIMIT {
            let bytes = std::fs::read(path)
                .map_err(|error| format!("Could not read the audio: {error}"))?;
            if let Ok(samples) = voice::decode(&bytes) {
                return Ok(samples);
            }
        }
    }
    let file =
        std::fs::File::open(path).map_err(|error| format!("Could not read the audio: {error}"))?;
    // From a file, so the decoder knows its length and may seek: an M4A whose
    // index (moov) follows its audio, as many recorders write it, needs both.
    let decoder = rodio::Decoder::try_from(file)
        .map_err(|error| format!("Could not decode the audio: {error}"))?;
    let channels = decoder.channels().get();
    let rate = decoder.sample_rate().get();
    // As for OGG/Opus, the decoded length is bounded, not the file's. The
    // budget is fixed, an hour of 48 kHz stereo, whatever rate and channels
    // the file claims: a file at a higher rate or with more channels gets a
    // shorter time, never more memory.
    let limit = voice::RATE as usize * 2 * voice::LONGEST_CLIP_SECONDS as usize;
    let interleaved: Vec<f32> = decoder.take(limit + 1).collect();
    if interleaved.len() > limit || too_long(interleaved.len(), channels, rate) {
        return Err("Could not decode the audio: it is too long to play".to_owned());
    }
    Ok(voice::mono_at_rate(&interleaved, channels, rate))
}

/// Whether `samples` interleaved over `channels` at `rate` last longer than
/// `voice::LONGEST_CLIP_SECONDS`. The sample budget alone lets a low-rate
/// file through, and resampling it to 48 kHz would multiply it.
fn too_long(samples: usize, channels: u16, rate: u32) -> bool {
    let frames = samples as u64 / u64::from(channels.max(1));
    frames > u64::from(rate) * voice::LONGEST_CLIP_SECONDS
}

type Outcome = Arc<Mutex<Option<Result<Vec<f32>, String>>>>;

/// Records from the chosen microphone until told to stop.
pub struct Recorder {
    started: Instant,
    stop: Arc<AtomicBool>,
    /// Loudness for each recorded 50 ms segment.
    levels: Arc<Mutex<Vec<f32>>>,
    /// While set, a new level waits for the window's next frame instead of
    /// asking for one, so the waveform steps with a screen reader attached.
    stepped: Arc<AtomicBool>,
    outcome: Outcome,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Recorder {
    pub fn start(waker: Waker) -> Self {
        Self::start_on(waker, None)
    }

    pub fn start_on(waker: Waker, device: Option<String>) -> Self {
        Self::spawn(waker, move |stop, levels, wake| {
            record(stop, levels, wake, device.as_deref())
        })
    }

    /// Records a synthetic voice instead of the microphone, at the pace a
    /// real take would, for offline demos: the waveform grows while it runs
    /// and sending it yields that many seconds of a speech-like tone.
    #[cfg(any(test, feature = "demo"))]
    pub fn simulated(waker: Waker) -> Self {
        Self::spawn(waker, rehearse)
    }

    fn spawn(
        waker: Waker,
        body: impl FnOnce(&AtomicBool, &Mutex<Vec<f32>>, &dyn Fn()) -> Result<Vec<f32>, String>
        + Send
        + 'static,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let levels: Arc<Mutex<Vec<f32>>> = Default::default();
        let stepped = Arc::new(AtomicBool::new(false));
        let outcome: Outcome = Default::default();
        let spawned = {
            let stop = Arc::clone(&stop);
            let levels = Arc::clone(&levels);
            let stepped = Arc::clone(&stepped);
            let outcome = Arc::clone(&outcome);
            std::thread::Builder::new()
                .name("voice-record".to_owned())
                .spawn(move || {
                    let wake = || {
                        if !stepped.load(Ordering::Relaxed) {
                            waker.wake();
                        }
                    };
                    let result = body(&stop, &levels, &wake);
                    *outcome.lock().unwrap_or_else(|p| p.into_inner()) = Some(result);
                    waker.wake();
                })
        };
        let thread = match spawned {
            Ok(thread) => Some(thread),
            Err(error) => {
                *outcome.lock().unwrap_or_else(|p| p.into_inner()) = Some(Err(error.to_string()));
                None
            }
        };
        Self {
            started: Instant::now(),
            stop,
            levels,
            stepped,
            outcome,
            thread,
        }
    }

    /// Simulated recorder for demos and tests.
    #[cfg(any(test, feature = "demo"))]
    pub fn rehearsal() -> Self {
        let levels: Vec<f32> = (0..90)
            .map(|index| 0.05 + 0.2 * ((index as f32 * 0.6).sin().abs()))
            .collect();
        Self {
            started: Instant::now() - Duration::from_millis(4_500),
            stop: Arc::new(AtomicBool::new(true)),
            levels: Arc::new(Mutex::new(levels)),
            stepped: Default::default(),
            outcome: Default::default(),
            thread: None,
        }
    }

    /// Creates a completed synthetic recording without opening an audio device.
    #[cfg(test)]
    pub(crate) fn recorded_fixture(samples: Vec<f32>) -> Self {
        let recorder = Self::rehearsal();
        *recorder.outcome.lock().unwrap_or_else(|p| p.into_inner()) = Some(Ok(samples));
        recorder
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    /// Stops new levels from asking for a frame of their own while
    /// `stepped`: the window then draws them on its stepped schedule.
    pub fn set_stepped(&self, stepped: bool) {
        self.stepped.store(stepped, Ordering::Relaxed);
    }

    #[cfg(test)]
    pub(crate) fn is_stepped(&self) -> bool {
        self.stepped.load(Ordering::Relaxed)
    }

    pub fn levels(&self) -> Vec<f32> {
        self.levels
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    /// Error that stopped recording early.
    pub fn failure(&self) -> Option<String> {
        match self
            .outcome
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
        {
            Some(Err(error)) => Some(error.clone()),
            _ => None,
        }
    }

    /// Stops and returns mono 48 kHz samples.
    pub fn finish(mut self) -> Result<Vec<f32>, String> {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        self.outcome
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
            .unwrap_or_else(|| Err("No audio was recorded".to_owned()))
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// A speech-like tone for [`Recorder::simulated`], one level per 50 ms.
#[cfg(any(test, feature = "demo"))]
fn rehearse(
    stop: &AtomicBool,
    levels: &Mutex<Vec<f32>>,
    wake: &dyn Fn(),
) -> Result<Vec<f32>, String> {
    let segment = voice::RATE as usize / 20;
    let mut samples = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        let start = samples.len();
        samples.extend((start..start + segment).map(|index| {
            let t = index as f32 / voice::RATE as f32;
            (t * 180.0 * std::f32::consts::TAU).sin()
                * 0.35
                * ((t * 2.3).sin() * (t * 0.9).cos()).abs()
        }));
        let peak = samples[start..]
            .iter()
            .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
        levels
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(peak * 0.7);
        wake();
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(samples)
}

fn record(
    stop: &AtomicBool,
    levels: &Mutex<Vec<f32>>,
    wake: &dyn Fn(),
    preferred: Option<&str>,
) -> Result<Vec<f32>, String> {
    use rodio::cpal::{
        SampleFormat,
        traits::{DeviceTrait, HostTrait, StreamTrait},
    };
    if stop.load(Ordering::Acquire) {
        return Ok(Vec::new());
    }
    let host = rodio::cpal::default_host();
    let device = match preferred {
        Some(name) => rodio::microphone::available_inputs()
            .map_err(|_| {
                "The microphone devices could not be listed. Check audio permissions.".to_owned()
            })?
            .into_iter()
            .find(|input| input.to_string() == name)
            .map(|input| input.into_inner())
            .ok_or_else(|| {
                "The selected microphone is unavailable. Choose a microphone in Settings."
                    .to_owned()
            })?,
        None => host.default_input_device().ok_or_else(|| {
            "No microphone is available. Connect one and check microphone permissions.".to_owned()
        })?,
    };
    let supported = match device.default_input_config() {
        Ok(config) => config,
        Err(_) => device
            .supported_input_configs()
            .map_err(|_| {
                "The microphone formats could not be read. Check microphone permissions.".to_owned()
            })?
            .next()
            .map(|config| {
                let rate = voice::RATE.clamp(config.min_sample_rate(), config.max_sample_rate());
                config.with_sample_rate(rate)
            })
            .ok_or_else(|| {
                "The microphone has no supported format. Choose another microphone.".to_owned()
            })?,
    };
    let config: rodio::cpal::StreamConfig = supported.clone().into();
    let channels = config.channels;
    let rate = config.sample_rate;
    if channels == 0 || channels > 32 || rate == 0 || rate > 192_000 {
        return Err(
            "The microphone format exceeds the supported limits. Choose another microphone.".into(),
        );
    }
    let (send, receive) = std::sync::mpsc::sync_channel(8);
    let failed = Arc::new(AtomicBool::new(false));
    if stop.load(Ordering::Acquire) {
        return Ok(Vec::new());
    }
    let stream = match supported.sample_format() {
        SampleFormat::F32 => record_stream::<f32>(&device, &config, send, failed.clone()),
        SampleFormat::F64 => record_stream::<f64>(&device, &config, send, failed.clone()),
        SampleFormat::I8 => record_stream::<i8>(&device, &config, send, failed.clone()),
        SampleFormat::I16 => record_stream::<i16>(&device, &config, send, failed.clone()),
        SampleFormat::I32 => record_stream::<i32>(&device, &config, send, failed.clone()),
        SampleFormat::I64 => record_stream::<i64>(&device, &config, send, failed.clone()),
        SampleFormat::U8 => record_stream::<u8>(&device, &config, send, failed.clone()),
        SampleFormat::U16 => record_stream::<u16>(&device, &config, send, failed.clone()),
        SampleFormat::U32 => record_stream::<u32>(&device, &config, send, failed.clone()),
        SampleFormat::U64 => record_stream::<u64>(&device, &config, send, failed.clone()),
        _ => {
            return Err(
                "The microphone sample format is unsupported. Choose another microphone.".into(),
            );
        }
    }
    .map_err(|_| {
        "Could not open the microphone. Check microphone permissions and other apps using it."
            .to_owned()
    })?;
    if stop.load(Ordering::Acquire) {
        return Ok(Vec::new());
    }
    stream
        .play()
        .map_err(|_| "Could not start the microphone. Check audio permissions.".to_owned())?;
    let result = collect_recording(stop, levels, wake, &receive, &failed, channels, rate);
    drop(stream);
    result
}

fn record_stream<T: rodio::cpal::SizedSample>(
    device: &rodio::cpal::Device,
    config: &rodio::cpal::StreamConfig,
    send: std::sync::mpsc::SyncSender<Vec<f32>>,
    failed: Arc<AtomicBool>,
) -> Result<rodio::cpal::Stream, rodio::cpal::BuildStreamError>
where
    f32: rodio::cpal::FromSample<T>,
{
    use rodio::cpal::traits::DeviceTrait;
    let overflow = failed.clone();
    device.build_input_stream(
        config,
        move |samples: &[T], _| {
            if samples.len() > 192000 {
                overflow.store(true, Ordering::Release);
                return;
            }
            let values = samples
                .iter()
                .copied()
                .map(|sample| sample.to_sample::<f32>())
                .collect();
            if send.try_send(values).is_err() {
                overflow.store(true, Ordering::Release);
            }
        },
        move |_| {
            failed.store(true, Ordering::Release);
        },
        None,
    )
}

fn collect_recording(
    stop: &AtomicBool,
    levels: &Mutex<Vec<f32>>,
    wake: &dyn Fn(),
    receive: &std::sync::mpsc::Receiver<Vec<f32>>,
    failed: &AtomicBool,
    channels: u16,
    rate: u32,
) -> Result<Vec<f32>, String> {
    let started = Instant::now();
    let mut heard = Vec::new();
    let mut last_audio = Instant::now();
    let window = (rate as usize * channels as usize / 20).max(1);
    let mut energy = 0.0;
    let mut count = 0;
    while !stop.load(Ordering::Acquire) && started.elapsed() < LONGEST_RECORDING {
        if failed.load(Ordering::Acquire) {
            return Err("The microphone stopped recording. Check its connection, permissions, and audio settings.".into());
        }
        match receive.recv_timeout(Duration::from_millis(10)) {
            Ok(values) => {
                if values.is_empty() {
                    continue;
                }
                if heard.len().saturating_add(values.len())
                    > 256 * 1024 * 1024 / std::mem::size_of::<f32>()
                {
                    return Err(
                        "The recording reached its memory limit. Record a shorter voice message."
                            .into(),
                    );
                }
                last_audio = Instant::now();
                for sample in &values {
                    energy += sample * sample;
                    count += 1;
                    if count == window {
                        levels
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .push((energy / count as f32).sqrt());
                        energy = 0.0;
                        count = 0;
                        wake();
                    }
                }
                heard.extend(values);
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if last_audio.elapsed() >= Duration::from_secs(5) {
                    return Err("The microphone stopped providing audio. Check its connection and permissions.".into());
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err("The microphone disconnected before recording finished.".into());
            }
        }
    }
    if failed.load(Ordering::Acquire) {
        return Err("The microphone stopped recording. Check its connection, permissions, and audio settings.".into());
    }
    if heard.is_empty() {
        return Err(
            "The microphone did not record any audio. Check its input level and permissions."
                .into(),
        );
    }
    Ok(voice::mono_at_rate(&heard, channels, rate))
}

/// Temporary recording path used before sending and archiving.
#[allow(dead_code)]
pub fn recording_path(dir: &Path) -> PathBuf {
    dir.join(format!("voice-{}.ogg", crate::util::now()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_stream_errors_never_return_a_partial_take() {
        let (send, receive) = std::sync::mpsc::sync_channel(8);
        send.send(vec![0.5; 2400]).unwrap();
        let stop = AtomicBool::new(false);
        let failed = AtomicBool::new(false);
        let result = collect_recording(
            &stop,
            &Mutex::new(Vec::new()),
            &|| {
                failed.store(true, Ordering::Release);
                stop.store(true, Ordering::Release);
            },
            &receive,
            &failed,
            1,
            48_000,
        );
        assert!(result.unwrap_err().contains("stopped recording"));
    }

    #[test]
    fn stopped_and_disconnected_recorders_finish_without_native_devices() {
        let (send, receive) = std::sync::mpsc::sync_channel(8);
        let stop = AtomicBool::new(true);
        let failed = AtomicBool::new(false);
        assert!(
            collect_recording(
                &stop,
                &Mutex::new(Vec::new()),
                &|| {},
                &receive,
                &failed,
                1,
                48_000
            )
            .unwrap_err()
            .contains("did not record")
        );
        drop(send);
        stop.store(false, Ordering::Release);
        assert!(
            collect_recording(
                &stop,
                &Mutex::new(Vec::new()),
                &|| {},
                &receive,
                &failed,
                1,
                48_000
            )
            .unwrap_err()
            .contains("disconnected")
        );
    }

    #[test]
    fn negotiated_stereo_recording_keeps_fifty_millisecond_levels_and_resamples() {
        let (send, receive) = std::sync::mpsc::sync_channel(8);
        send.send(vec![0.25; 1600]).unwrap();
        let stop = AtomicBool::new(false);
        let levels = Mutex::new(Vec::new());
        let result = collect_recording(
            &stop,
            &levels,
            &|| {
                stop.store(true, Ordering::Release);
            },
            &receive,
            &AtomicBool::new(false),
            2,
            16_000,
        )
        .unwrap();
        assert_eq!(levels.lock().unwrap().len(), 1);
        assert!((result.len() as isize - 2400).abs() <= 3);
        assert!(result.iter().all(|sample| (*sample - 0.25).abs() < 0.001));
    }

    #[test]
    #[ignore = "opens physical output with synthetic silence only"]
    fn synthetic_silence_uses_the_current_default_and_stream_errors_request_reopening() {
        use rodio::cpal::traits::{DeviceTrait, HostTrait};
        let expected = rodio::cpal::default_host()
            .default_output_device()
            .expect("default output")
            .id()
            .ok();
        let mut output = open_output().expect("open selected output");
        assert_eq!(output.device, expected);
        let player = rodio::Player::connect_new(output.mixer());
        player.append(SamplesBuffer::new(mono(), rate(), vec![0.0; 2400]));
        player.sleep_until_end();
        output.failed.store(true, Ordering::Release);
        assert!(output.route_changed());
        drop(output);
        let reopened = open_output().expect("reopen selected output");
        assert_eq!(reopened.device, expected);
    }

    /// A stepped recorder keeps recording, but its levels stop asking the
    /// window for frames of their own; unstepped, they ask again.
    #[test]
    fn a_stepped_recorder_records_without_asking_for_frames() {
        let ctx = egui::Context::default();
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = Arc::clone(&asked);
        ctx.set_request_repaint_callback(move |_| {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        // Once egui asks for no frame, the next request calls back.
        let settle = || crate::motion::tests::settle(&ctx);
        let waker = Waker::default();
        waker.attach(&ctx);
        let recorder = Recorder::simulated(waker);
        recorder.set_stepped(true);
        // Let a level already under way land first.
        std::thread::sleep(Duration::from_millis(80));
        settle();
        asked.store(0, Ordering::SeqCst);
        let before = recorder.levels().len();
        // Busy machines oversleep, so wait for progress instead of a fixed time.
        let waited = |done: &dyn Fn() -> bool| {
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            while !done() && std::time::Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            done()
        };
        assert!(
            waited(&|| recorder.levels().len() >= before + 4),
            "still recording"
        );
        assert_eq!(asked.load(Ordering::SeqCst), 0);
        recorder.set_stepped(false);
        assert!(waited(&|| asked.load(Ordering::SeqCst) >= 1));
        recorder.finish().expect("recorded");
    }

    #[test]
    fn a_clip_that_finished_is_handed_back_once() {
        let mut player = Player::new(crate::backend::Waker::default());
        player.finished = Some("clip".into());
        assert_eq!(player.take_finished().as_deref(), Some("clip"));
        assert_eq!(player.take_finished(), None, "the app takes it once");
        player.finished = Some("other".into());
        player.stop();
        assert_eq!(
            player.take_finished(),
            None,
            "a clip the reader stopped is not one that played to its end"
        );
    }

    #[test]
    fn speed_labels_match_the_button() {
        assert_eq!(speed_label(SPEEDS[0]), "1x");
        assert_eq!(speed_label(SPEEDS[1]), "1.25x");
        assert_eq!(speed_label(SPEEDS[2]), "1.5x");
        assert_eq!(speed_label(SPEEDS[3]), "1.75x");
        assert_eq!(speed_label(SPEEDS[4]), "2x");
    }

    #[test]
    fn the_chip_cycles_like_the_phone() {
        assert_eq!(next_cycled_speed(1.0), 1.5);
        assert_eq!(next_cycled_speed(1.5), 2.0);
        assert_eq!(next_cycled_speed(2.0), 1.0);
        // A speed chosen from the menu moves on to the next faster one.
        assert_eq!(next_cycled_speed(1.25), 1.5);
        assert_eq!(next_cycled_speed(1.75), 2.0);
    }

    #[test]
    fn unsupported_speeds_snap_to_the_nearest_supported_one() {
        assert_eq!(supported_speed(1.3), 1.25);
        assert_eq!(supported_speed(1.4), 1.5);
        assert_eq!(supported_speed(1.8), 1.75);
        assert_eq!(supported_speed(0.5), 1.0);
        assert_eq!(supported_speed(4.0), 2.0);
        assert_eq!(supported_speed(f32::INFINITY), 1.0);
        for speed in SPEEDS {
            assert_eq!(supported_speed(speed), speed);
        }
        let mut player = Player::new(Waker::default());
        assert_eq!(player.set_speed(1.3), 1.25);
        assert_eq!(player.speed(), 1.25);
    }

    #[test]
    fn setting_a_speed_clamps_to_the_supported_range() {
        let mut player = Player::new(Waker::default());
        assert_eq!(player.speed(), SPEEDS[0]);
        player.set_speed(1.75);
        assert_eq!(player.speed(), 1.75);
        // Beyond the fastest speed clamps to it.
        player.set_speed(4.0);
        assert_eq!(player.speed(), SPEEDS[SPEEDS.len() - 1]);
        // A non-finite speed plays at 1x.
        player.set_speed(f32::NAN);
        assert_eq!(player.speed(), SPEEDS[0]);
    }

    #[test]
    fn a_speed_still_building_keeps_the_queued_one() {
        let samples = Arc::new(vec![0.0; 12]);
        let one_and_a_half = Arc::new(vec![0.0; 8]);
        let double = Arc::new(vec![0.0; 6]);
        let loaded = Loaded {
            message: "clip".to_owned(),
            len: samples.len(),
            samples: Arc::clone(&samples),
            buffer: Arc::clone(&one_and_a_half),
            factor: 1.5,
            base: Duration::ZERO,
            paused: false,
            done: false,
        };
        let mut stretches = vec![(1.5, Arc::clone(&one_and_a_half))];

        let (buffer, factor) = Player::buffer_for(&loaded, &stretches, 2.0);
        assert!(Arc::ptr_eq(&buffer, &one_and_a_half));
        assert_eq!(factor, 1.5);

        stretches.push((2.0, Arc::clone(&double)));
        let (buffer, factor) = Player::buffer_for(&loaded, &stretches, 2.0);
        assert!(Arc::ptr_eq(&buffer, &double));
        assert_eq!(factor, 2.0);
        // Both built speeds stay available when cycling back.
        let (buffer, _) = Player::buffer_for(&loaded, &stretches, 1.5);
        assert!(Arc::ptr_eq(&buffer, &one_and_a_half));
        let (buffer, factor) = Player::buffer_for(&loaded, &stretches, 1.0);
        assert!(Arc::ptr_eq(&buffer, &samples));
        assert_eq!(factor, 1.0);
    }

    #[test]
    fn a_speed_is_preparing_until_the_clip_plays_at_it() {
        let samples = Arc::new(vec![0.0; 12]);
        let mut player = Player::new(Waker::default());
        player.loaded = Some(Loaded {
            message: "clip".to_owned(),
            len: samples.len(),
            buffer: Arc::clone(&samples),
            samples,
            factor: 1.0,
            base: Duration::ZERO,
            paused: true,
            done: false,
        });
        assert!(!player.preparing_speed("clip"));
        player.speed = 2.0;
        assert!(player.preparing_speed("clip"));
        assert!(!player.preparing_speed("another clip"));
        if let Some(loaded) = player.loaded.as_mut() {
            loaded.factor = 2.0;
        }
        assert!(!player.preparing_speed("clip"));
    }

    #[test]
    fn unusable_speeds_are_kept_in_range() {
        let mut player = Player::new(Waker::default());
        player.set_speed(f32::NAN);
        assert_eq!(player.speed(), 1.0);
        player.set_speed(f32::INFINITY);
        assert_eq!(player.speed(), 1.0);
        player.set_speed(50.0);
        assert_eq!(player.speed(), 2.0);
        player.set_speed(-3.0);
        assert_eq!(player.speed(), 1.0);
    }

    #[test]
    fn going_back_to_one_x_cancels_the_outstanding_compression() {
        let mut player = Player::new(Waker::default());
        let cancelled = Arc::new(AtomicBool::new(false));
        player.set_speed(2.0);
        player.stretching = Some(Stretching {
            factor: 2.0,
            slot: Default::default(),
            cancelled: Arc::clone(&cancelled),
        });
        player.set_speed(1.0);
        assert!(player.stretching.is_none());
        assert!(cancelled.load(Ordering::Relaxed));
    }

    #[test]
    fn resume_offsets_keep_sample_precision_for_long_clips() {
        let position = Duration::from_secs(30_000) + Duration::from_nanos(500_000);
        assert_eq!(sample_offset(position, 1.0, usize::MAX), 1_440_000_024);
        assert_eq!(sample_offset(position, 2.0, usize::MAX), 720_000_012);
        assert_eq!(sample_offset(position, 1.0, 100), 100);
    }

    #[test]
    fn pausing_a_clip_releases_output_and_keeps_its_position() {
        let samples = Arc::new(vec![0.5; 480_000]);
        let mut player = Player::new(Waker::default());
        player.loaded = Some(Loaded {
            message: "clip".to_owned(),
            len: samples.len(),
            buffer: Arc::clone(&samples),
            samples,
            factor: 2.0,
            base: Duration::from_secs(1),
            paused: true,
            done: false,
        });
        assert_eq!(player.status("clip").state, State::Paused);
        assert!(player.output.is_none());
        if player.toggle("clip", Path::new("unused")).is_ok() {
            assert!(player.output.is_some(), "playing clip has output");
            assert_eq!(player.status("clip").state, State::Playing);
            let position = player.status("clip").position;
            assert!(position >= Duration::from_secs(1), "playback advanced");
            player.toggle("clip", Path::new("unused")).unwrap();
            assert!(player.output.is_none(), "a paused clip releases output");
            assert_eq!(player.status("clip").state, State::Paused);
            assert_eq!(player.status("clip").position, position);
            player.set_speed(1.0);
            player.poll().unwrap();
            assert!(player.output.is_none(), "changing speed keeps it released");
            assert!(!player.preparing_speed("clip"));
            assert_eq!(player.status("clip").position, position);
            assert!(player.take_finished().is_none(), "pausing is not finishing");
        }
    }

    #[test]
    fn a_finished_clip_frees_its_samples_but_keeps_its_length() {
        let samples = Arc::new(vec![0.0; 4_800]);
        let mut player = Player::new(Waker::default());
        player.stretches.push((2.0, Arc::new(vec![0.0; 2_400])));
        player.loaded = Some(Loaded {
            message: "clip".to_owned(),
            len: samples.len(),
            buffer: Arc::clone(&samples),
            samples,
            factor: 1.0,
            base: Duration::ZERO,
            paused: false,
            done: false,
        });
        player.speed = 2.0;
        if let Some(loaded) = player.loaded.as_mut() {
            loaded.done = true;
            loaded.samples = Arc::new(Vec::new());
            loaded.buffer = Arc::clone(&loaded.samples);
        }
        player.ensure_stretch();
        assert!(player.stretching.is_none(), "nothing to compress once done");
        let status = player.status("clip");
        assert_eq!(status.state, State::Idle);
        assert_eq!(status.total, clip_length(4_800));
    }

    /// Plays a one-second test tone:
    /// `cargo test audio::tests::plays -- --ignored --nocapture`.
    #[test]
    #[ignore = "makes a sound on this machine"]
    fn plays_a_clip_on_this_machine() {
        let dir = std::env::temp_dir();
        let path = dir.join("zapfast-audio-test.ogg");
        let tone: Vec<f32> = (0..voice::RATE)
            .map(|i| (i as f32 * 330.0 * std::f32::consts::TAU / voice::RATE as f32).sin() * 0.3)
            .collect();
        std::fs::write(&path, voice::encode(&tone).expect("encodes")).expect("written");
        let mut player = Player::new(Waker::default());
        player.toggle("clip", &path).expect("starts decoding");
        assert_eq!(player.status("clip").state, State::Loading);
        let started = Instant::now();
        let mut seen_playing = false;
        while started.elapsed() < Duration::from_secs(3) {
            player.poll().expect("plays");
            let status = player.status("clip");
            if status.state == State::Playing && status.position > Duration::from_millis(300) {
                seen_playing = true;
                eprintln!("playing at {:?} of {:?}", status.position, status.total);
            }
            if seen_playing && status.state == State::Idle {
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        assert!(seen_playing, "never heard it playing");
        assert_eq!(player.status("clip").state, State::Idle, "ends on its own");
        assert_eq!(player.bars("clip").map(<[u8]>::len), Some(voice::BARS));
        let _ = std::fs::remove_file(path);
    }

    /// Plays a two-second tone at double speed and checks the position
    /// outruns the clock:
    /// `cargo test audio::tests::doubles -- --ignored --nocapture`.
    #[test]
    #[ignore = "makes a sound on this machine"]
    fn doubles_the_position_rate_on_this_machine() {
        let dir = std::env::temp_dir();
        let path = dir.join("zapfast-audio-speed-test.ogg");
        let tone: Vec<f32> = (0..voice::RATE * 2)
            .map(|i| (i as f32 * 330.0 * std::f32::consts::TAU / voice::RATE as f32).sin() * 0.3)
            .collect();
        std::fs::write(&path, voice::encode(&tone).expect("encodes")).expect("written");
        let mut player = Player::new(Waker::default());
        player.set_speed(2.0);
        player.toggle("clip", &path).expect("starts decoding");
        let started = Instant::now();
        let mut seen: Vec<(Duration, Duration)> = Vec::new();
        while started.elapsed() < Duration::from_secs(6) {
            player.poll().expect("plays");
            let status = player.status("clip");
            // The clip starts at 1x while its compression builds; measure
            // only after the compressed buffer has taken over.
            if status.state == State::Playing && status.position > Duration::from_millis(600) {
                seen.push((started.elapsed(), status.position));
            }
            if status.state == State::Idle && !seen.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        let (first_wall, first_position) = seen.first().expect("played");
        let (last_wall, last_position) = seen.last().expect("played");
        let wall = *last_wall - *first_wall;
        let advanced = *last_position - *first_position;
        assert!(wall > Duration::from_millis(200), "played for {wall:?}");
        assert!(
            advanced.as_secs_f32() >= 1.5 * wall.as_secs_f32(),
            "position advanced {advanced:?} over {wall:?} of wall time"
        );
        let _ = std::fs::remove_file(path);
    }

    /// Records one second from the default microphone:
    /// `cargo test audio::tests::records -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs a microphone"]
    fn records_a_second_on_this_machine() {
        let recorder = Recorder::start(Waker::default());
        std::thread::sleep(Duration::from_millis(1_000));
        assert!(recorder.failure().is_none(), "{:?}", recorder.failure());
        let levels = recorder.levels();
        let heard = recorder.finish().expect("something was heard");
        eprintln!("{} samples, {} level readings", heard.len(), levels.len());
        assert!(
            heard.len() > voice::RATE as usize * 8 / 10,
            "{}",
            heard.len()
        );
        assert!(levels.len() >= 15, "{}", levels.len());
    }

    #[test]
    fn a_low_rate_file_is_bounded_by_its_time_not_its_samples() {
        let hour = voice::LONGEST_CLIP_SECONDS as usize;
        assert!(!too_long(48_000 * 2 * hour, 2, 48_000));
        assert!(too_long(48_000 * 2 * hour + 2, 2, 48_000));
        assert!(too_long(48_000 * 2 * hour, 2, 8_000));
        assert!(too_long(48_000, 1, 1));
        assert!(!too_long(48_000, 1, 48_000));
    }

    /// An M4A whose index (moov) follows its audio, as many recorders and
    /// ffmpeg write one, decodes: the decoder seeks to the index.
    #[test]
    fn an_m4a_with_its_index_after_the_audio_decodes() {
        let path = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/audio/index-at-end.m4a"
        ));
        let bytes = std::fs::read(path).expect("fixture");
        let at = |atom: &[u8]| bytes.windows(4).position(|window| window == atom);
        assert!(
            at(b"moov") > at(b"mdat"),
            "the fixture keeps its index last"
        );
        let samples = decode_file(path).expect("decodes");
        // Half a second of a 440 Hz tone, give or take the encoder's padding.
        let seconds = samples.len() as f64 / f64::from(voice::RATE);
        assert!((0.4..0.7).contains(&seconds), "{seconds}");
        assert!(samples.iter().any(|sample| sample.abs() > 0.05));
    }

    #[test]
    fn decode_file_decodes_ogg_opus_and_rejects_corrupt_streams_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let tone: Vec<f32> = (0..voice::RATE / 4)
            .map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / voice::RATE as f32).sin() * 0.4)
            .collect();
        let ogg_path = dir.path().join("note.ogg");
        std::fs::write(&ogg_path, voice::encode(&tone).unwrap()).unwrap();
        let decoded = decode_file(&ogg_path).expect("decodes OGG/Opus");
        assert!(decoded.len() >= voice::RATE as usize / 5);

        let corrupt = dir.path().join("corrupt.ogg");
        std::fs::write(&corrupt, b"OggS\x00not-really-ogg-or-vorbis").unwrap();
        assert!(decode_file(&corrupt).is_err());

        assert!(decode_file(&dir.path().join("missing.mp3")).is_err());
    }
}
