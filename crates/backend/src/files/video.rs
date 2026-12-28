//! Smaller videos and the sound of a video, with the encoders of Windows. They use the graphics card when it can encode and
//! the processor otherwise.

use super::ending::{Ending, ending};
use super::output::{Output, beside};
use super::{Frame, Job, Outcome, Reason, Trouble};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use windows::Foundation::TimeSpan;
use windows::Graphics::Imaging::{
    BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode,
};
use windows::Media::Editing::{MediaClip, MediaComposition, VideoFramePrecision};
use windows::Media::MediaProperties::{AudioEncodingQuality, MediaEncodingProfile, VideoEncodingQuality};
use windows::Media::Transcoding::MediaTranscoder;
use windows::Storage::StorageFile;
use windows::core::HSTRING;
use windows_collections::IIterable;
use windows_future::AsyncActionProgressHandler;

/// Shorter sides to choose from when a video has to fit.
const STEPS: [f64; 8] = [2160.0, 1440.0, 1080.0, 720.0, 540.0, 480.0, 360.0, 240.0];
/// Bits for a pixel that look well in any video, and the least that is worth watching. Encoders do not get lower either.
const GOOD: f64 = 0.07;
const LEAST: f64 = 0.02;
/// With this many a large picture still looks better than a smaller one with more bits for each pixel.
const ENOUGH: f64 = 0.03;
/// The encoder misses its rate by up to a tenth.
const AIM: f64 = 0.93;
const TRIES: u32 = 4;
/// Anything above this part of its size is no smaller video.
const WORTH: f64 = 0.95;
const FASTEST: f64 = 30.0;
/// Bits in a second for the sound, and for that of a video that has few.
const SOUND: (f64, f64) = (128_000.0, 96_000.0);
const FEW: f64 = 1_200_000.0;
/// Bits in a second that a trimmed video gets at least, and its shortest length (seconds).
const LOWEST: u32 = 300_000;
const SHORTEST: f64 = 0.2;
/// Pictures along a video.
const FRAMES: usize = 8;
/// Units of `TimeSpan` in a second.
const SECOND: f64 = 1e7;

/// The numbers of a video that decide how to encode it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub bytes: u64,
    pub seconds: f64,
    /// As stored: a phone held upright stores a lying picture and how to turn it.
    width: u32,
    height: u32,
    fps: f64,
    sound: bool,
}

/// What would become of a video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Smaller {
    pub bytes: u64,
    /// The shorter side of its picture.
    pub side: u32,
}

/// How far a video is made smaller when nothing says how large it may get.
struct Level {
    /// Of its bits.
    part: f64,
    /// Shorter sides to choose from. It gets the first that leaves at most `worth` of its bits, or else the last.
    sides: &'static [f64],
    worth: f64,
    /// The most frames in a second.
    fps: f64,
    /// Bits for a pixel that are plenty.
    plenty: f64,
}

impl Level {
    fn of(job: Job) -> Self {
        let (part, sides, worth, fps, plenty): (_, &[f64], _, _, _) = match job {
            // The picture stays as large and as smooth as it is.
            Job::Light => (0.7, &[f64::INFINITY], WORTH, f64::INFINITY, 0.15),
            Job::Least => (0.2, &[480.0, 360.0], 0.21, FASTEST, GOOD),
            // Blurred is worse than a little larger.
            _ => (0.45, &[1080.0, 720.0, 540.0], 0.75, FASTEST, 0.1),
        };
        Self {
            part,
            sides,
            worth,
            fps,
            plenty,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Plan {
    width: u32,
    height: u32,
    fps: f64,
    /// Bits in a second.
    video: u32,
    sound: u32,
}

/// Encoders want even numbers. Half a pixel is not worth another two.
fn even(value: f64) -> u32 {
    (((value + 0.5) / 2.0) as u32 * 2).max(2)
}

impl Clip {
    /// The shorter side of the picture.
    pub fn side(&self) -> u32 {
        self.width.min(self.height)
    }

    /// What `job` makes of it, about. `limit`: the most bytes it may get. `None` when it cannot get that small, or no
    /// smaller at all.
    pub fn smaller(&self, job: Job, limit: Option<u64>) -> Option<Smaller> {
        let plan = self.plan(job, limit, 1.0)?;
        Some(Smaller {
            bytes: ((f64::from(plan.video) + f64::from(plan.sound)) * self.seconds / 8.0) as u64,
            side: plan.width.min(plan.height),
        })
    }

    /// The fewest bytes it can be made to fit in.
    pub fn least(&self) -> u64 {
        let sound = if self.sound { SOUND.1 } else { 0.0 };
        ((self.least_bits() + sound) * self.seconds / 8.0 / AIM).ceil() as u64 + 1
    }

    /// Bits in a second for a picture with this shorter side, or as large as it is.
    fn need(&self, side: f64, fps: f64, bits: f64) -> f64 {
        let scale = (side / f64::from(self.side())).min(1.0);
        f64::from(self.width) * scale * f64::from(self.height) * scale * fps * bits
    }

    /// Bits for a pixel with which its picture need not get smaller. A video that does with few, such as a recording of a
    /// screen, goes on doing so.
    fn enough(&self) -> f64 {
        let was = self.bytes as f64 * 8.0 / self.seconds;
        (was / self.need(f64::INFINITY, self.fps, 1.0)).clamp(LEAST, ENOUGH)
    }

    fn least_bits(&self) -> f64 {
        self.need(STEPS[STEPS.len() - 1], self.fps.min(FASTEST), LEAST)
    }

    /// `share` is less than 1 after a try that came out too large.
    fn plan(&self, job: Job, limit: Option<u64>, share: f64) -> Option<Plan> {
        let was = self.bytes as f64 * 8.0 / self.seconds;
        let level = Level::of(job);
        let total = share
            * match limit {
                Some(limit) => limit.min(self.bytes) as f64 * 8.0 / self.seconds * AIM,
                None => was * level.part,
            };
        let sound = match total {
            _ if !self.sound => 0.0,
            total if total > FEW => SOUND.0,
            _ => SOUND.1,
        };
        let enough = self.enough();
        let (video, fps, side) = if limit.is_some() {
            let video = total - sound;
            if video < self.least_bits() {
                return None;
            }
            // As smooth as it was where that costs nothing else.
            let smooth = self.need(f64::INFINITY, self.fps, GOOD) <= video;
            let fps = if smooth { self.fps } else { self.fps.min(FASTEST) };
            let mut steps = STEPS.into_iter();
            let fits = steps.clone().find(|&side| self.need(side, fps, enough) <= video);
            (video, fps, fits.or_else(|| steps.next_back())?)
        } else {
            let fps = self.fps.min(level.fps);
            let bits = |side: f64| {
                let plenty = self.need(side, fps, level.plenty);
                (total - sound).min(plenty).max(self.need(side, fps, enough))
            };
            let mut sides = level.sides.iter().copied();
            let fits = sides.clone().find(|&side| bits(side) + sound <= was * level.worth);
            let side = fits.or_else(|| sides.next_back())?;
            let video = bits(side);
            if video + sound >= was * WORTH {
                return None;
            }
            (video, fps, side)
        };
        let scale = (side / f64::from(self.side())).min(1.0);
        Some(Plan {
            width: even(f64::from(self.width) * scale),
            height: even(f64::from(self.height) * scale),
            fps,
            video: video as u32,
            sound: sound as u32,
        })
    }
}

fn file(path: &Path) -> Outcome<StorageFile> {
    if ending(path) == Ending::Missing {
        return Err(Trouble::new(Reason::Half, path.display()));
    }
    StorageFile::GetFileFromPathAsync(&HSTRING::from(path))
        .and_then(|file| file.join())
        .map_err(|e| Trouble::new(Reason::Read, format!("{}: {e}", path.display())))
}

fn look(path: &Path, source: &StorageFile) -> Outcome<Clip> {
    let codec = |e: windows::core::Error| Trouble::new(Reason::Codec, format!("{}: {e}", path.display()));
    let profile = MediaEncodingProfile::CreateFromFileAsync(source)
        .and_then(|profile| profile.join())
        .map_err(codec)?;
    let video = profile.Video().map_err(codec)?;
    let rate = video.FrameRate()?;
    let fps = f64::from(rate.Numerator()?) / f64::from(rate.Denominator()?.max(1));
    let seconds = source
        .Properties()?
        .GetVideoPropertiesAsync()?
        .join()?
        .Duration()?
        .Duration as f64
        / SECOND;
    let found = Clip {
        bytes: std::fs::metadata(path).map_err(Trouble::read(path))?.len(),
        seconds,
        width: video.Width()?,
        height: video.Height()?,
        fps: if fps > 1.0 { fps } else { FASTEST },
        sound: profile.Audio().is_ok(),
    };
    if found.seconds <= 0.0 || found.width == 0 || found.height == 0 {
        return Err(Trouble::new(Reason::Codec, format!("{}: {found:?}", path.display())));
    }
    Ok(found)
}

pub(super) fn clip(path: &Path) -> Outcome<Clip> {
    look(path, &file(path)?)
}

/// A smaller video: of at most `limit` bytes, or as `job` has it.
pub(super) fn shrink(
    path: &Path,
    name: &str,
    job: Job,
    limit: Option<u64>,
    done: &mut dyn FnMut(f32),
) -> Outcome<(PathBuf, u64)> {
    let source = file(path)?;
    let clip = look(path, &source)?;
    // Larger than it was makes no sense either.
    let most = limit.unwrap_or(u64::MAX).min((clip.bytes as f64 * WORTH) as u64);
    let mut share = 1.0;
    let mut last = None;
    for number in 0..TRIES {
        let plan = clip
            .plan(job, limit, share)
            .ok_or(if limit.is_some() { Reason::Long } else { Reason::Small })?;
        if last.replace(plan) == Some(plan) {
            // The encoder does not get lower.
            break;
        }
        let out = Output::new(beside(path), name, "mp4");
        // Another try goes on from where the bar stands: it never runs back.
        let from = if number == 0 {
            0.0
        } else {
            1.0 - 0.5f32.powi(number as i32)
        };
        encode(&source, &out.path, &plan, None, &mut |part| {
            done(from + (1.0 - from) * part)
        })?;
        let after = out.bytes();
        if after > 0 && after <= most {
            return Ok((out.keep()?, after));
        }
        share *= (most as f64 / after.max(1) as f64).min(1.0) * AIM;
    }
    Err(Reason::Small.into())
}

/// Only what lies between `from` and `to` (seconds), as sharp as it was.
pub(super) fn trim(
    path: &Path,
    name: &str,
    (from, to): (f64, f64),
    done: &mut dyn FnMut(f32),
) -> Outcome<(PathBuf, u64)> {
    let source = file(path)?;
    let video = look(path, &source)?;
    let (from, to) = (from.clamp(0.0, video.seconds), to.clamp(0.0, video.seconds));
    if to - from < SHORTEST {
        return Err(Trouble::new(
            Reason::Unknown,
            format!("nothing between {from} and {to}"),
        ));
    }
    let sound = if video.sound { 160_000 } else { 0 };
    let bits = video.bytes as f64 * 8.0 / video.seconds;
    let plan = Plan {
        width: even(f64::from(video.width)),
        height: even(f64::from(video.height)),
        fps: video.fps,
        video: (bits as u32).saturating_sub(sound).max(LOWEST),
        sound,
    };
    let out = Output::new(beside(path), name, "mp4");
    encode(&source, &out.path, &plan, Some((from, to)), done)?;
    let after = out.bytes();
    Ok((out.keep()?, after))
}

/// How long the video is, and pictures from along it, at most `side` pixels high.
pub(super) fn film(path: &Path, side: u32) -> Outcome<(f64, Vec<Frame>)> {
    let source = file(path)?;
    let video = look(path, &source)?;
    let codec = |e: windows::core::Error| Trouble::new(Reason::Codec, format!("{}: {e}", path.display()));
    let clip = MediaClip::CreateFromFileAsync(&source)?.join().map_err(codec)?;
    let film = MediaComposition::new()?;
    film.Clips()?.Append(&clip)?;
    let times: Vec<TimeSpan> = (0..FRAMES)
        .map(|i| span(video.seconds * (i as f64 + 0.5) / FRAMES as f64))
        .collect();
    // In a long video every frame between two key frames would have to be decoded first.
    let near = if video.seconds < 60.0 {
        VideoFramePrecision::NearestFrame
    } else {
        VideoFramePrecision::NearestKeyFrame
    };
    let times: IIterable<TimeSpan> = times.into();
    let shots = film
        .GetThumbnailsAsync(&times, 0, side as i32, near)?
        .join()
        .map_err(codec)?;
    let mut frames = Vec::with_capacity(FRAMES);
    for shot in shots {
        let decoder = BitmapDecoder::CreateAsync(&shot)?.join()?;
        let pixels = decoder
            .GetPixelDataTransformedAsync(
                BitmapPixelFormat::Bgra8,
                BitmapAlphaMode::Premultiplied,
                &BitmapTransform::new()?,
                ExifOrientationMode::IgnoreExifOrientation,
                ColorManagementMode::DoNotColorManage,
            )?
            .join()?
            .DetachPixelData()?;
        frames.push(Frame {
            width: decoder.PixelWidth()?,
            height: decoder.PixelHeight()?,
            bgra: STANDARD.encode(&pixels[..]),
        });
    }
    Ok((video.seconds, frames))
}

fn span(seconds: f64) -> TimeSpan {
    TimeSpan {
        Duration: (seconds * SECOND) as i64,
    }
}

fn encode(
    source: &StorageFile,
    to: &Path,
    plan: &Plan,
    part: Option<(f64, f64)>,
    done: &mut dyn FnMut(f32),
) -> Outcome<()> {
    let profile = MediaEncodingProfile::CreateMp4(VideoEncodingQuality::HD720p)?;
    let video = profile.Video()?;
    video.SetWidth(plan.width)?;
    video.SetHeight(plan.height)?;
    video.SetBitrate(plan.video)?;
    video.FrameRate()?.SetNumerator((plan.fps * 1000.0).round() as u32)?;
    video.FrameRate()?.SetDenominator(1000)?;
    if plan.sound == 0 {
        profile.SetAudio(None)?;
    } else {
        profile.Audio()?.SetBitrate(plan.sound)?;
    }
    transcode(source, to, &profile, part, done)
}

/// The sound of `path` as MP3.
pub(super) fn sound(path: &Path, name: &str, done: &mut dyn FnMut(f32)) -> Outcome<(PathBuf, u64)> {
    let source = file(path)?;
    if super::kind_of(path) == super::Kind::Video && !look(path, &source)?.sound {
        return Err(Reason::NoSound.into());
    }
    let out = Output::new(beside(path), name, "mp3");
    let profile = MediaEncodingProfile::CreateMp3(AudioEncodingQuality::High)?;
    transcode(&source, &out.path, &profile, None, done)?;
    let after = out.bytes();
    Ok((out.keep()?, after))
}

fn transcode(
    source: &StorageFile,
    to: &Path,
    profile: &MediaEncodingProfile,
    part: Option<(f64, f64)>,
    done: &mut dyn FnMut(f32),
) -> Outcome<()> {
    // The transcoder writes into a file that is there.
    std::fs::File::create(to)?;
    let target = file(to)?;
    let transcoder = MediaTranscoder::new()?;
    transcoder.SetHardwareAccelerationEnabled(true)?;
    transcoder.SetAlwaysReencode(true)?;
    if let Some((from, to)) = part {
        transcoder.SetTrimStartTime(span(from))?;
        transcoder.SetTrimStopTime(span(to))?;
    }
    let ready = transcoder
        .PrepareFileTranscodeAsync(source, &target, profile)
        .and_then(|ready| ready.join())
        .map_err(coding)?;
    if !ready.CanTranscode()? {
        // Windows tells "unknown" for a source it cannot make out.
        return Err(Trouble::new(Reason::Codec, format!("{:?}", ready.FailureReason()?)));
    }
    let run = ready.TranscodeAsync()?;
    let (tx, rx) = std::sync::mpsc::channel();
    run.SetProgress(&AsyncActionProgressHandler::new(move |_, percent| {
        let _ = tx.send(*percent);
        Ok(())
    }))?;
    // Ends when the job has ended and let go of the sender, or with the first answer after that.
    std::thread::scope(|scope| {
        let end = scope.spawn(|| run.join());
        while !end.is_finished() {
            if super::worker::is_stopped() {
                // It holds the file until then.
                let _ = run.Cancel();
            }
            if let Ok(percent) = rx.recv_timeout(std::time::Duration::from_millis(100)) {
                done((percent / 100.0) as f32);
            }
        }
        end.join().unwrap_or_else(|e| std::panic::resume_unwind(e))
    })
    .map_err(coding)
}

/// What goes wrong while reading or writing a video or a sound is mostly the matter of a codec.
fn coding(e: windows::core::Error) -> Trouble {
    let trouble = Trouble::from(e);
    let reason = if trouble.reason == Reason::Unknown {
        Reason::Codec
    } else {
        trouble.reason
    };
    Trouble::new(reason, trouble.detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHONE: Clip = Clip {
        bytes: 200_000_000,
        seconds: 60.0,
        width: 3840,
        height: 2160,
        fps: 60.0,
        sound: true,
    };
    const DISCORD: Option<u64> = Some(20_000_000);

    #[test]
    fn a_video_gets_as_large_a_picture_as_its_bits_allow() {
        let discord = PHONE.plan(Job::Discord, DISCORD, 1.0).unwrap();
        assert_eq!((discord.width, discord.height, discord.fps), (1920, 1080, 30.0));
        assert!((f64::from(discord.video + discord.sound) * 60.0 / 8.0 - 18_600_000.0).abs() < 100.0);
        let long = Clip {
            seconds: 600.0,
            ..PHONE
        };
        let long = long.plan(Job::Discord, DISCORD, 1.0).unwrap();
        assert!(long.height < 480 && long.sound == 96_000, "{long:?}");
        let film = Clip {
            seconds: 7200.0,
            ..PHONE
        };
        assert_eq!(
            film.plan(Job::Discord, DISCORD, 1.0),
            None,
            "nothing worth watching would be left"
        );
    }

    #[test]
    fn a_small_picture_is_never_enlarged_and_stays_even() {
        let small = Clip {
            width: 639,
            height: 361,
            ..PHONE
        };
        for job in [Job::Light, Job::Shrink, Job::Least] {
            let plan = small.plan(job, None, 1.0).unwrap();
            assert_eq!((plan.width, plan.height), (638, 360), "{job:?}");
        }
        let silent = Clip { sound: false, ..PHONE };
        assert_eq!(silent.plan(Job::Discord, DISCORD, 1.0).unwrap().sound, 0);
    }

    #[test]
    fn every_level_is_smaller_than_the_one_before() {
        let lean = Clip {
            bytes: 30_000_000,
            width: 1920,
            height: 1080,
            fps: 30.0,
            ..PHONE
        };
        for clip in [PHONE, lean] {
            let [light, medium, least] =
                [Job::Light, Job::Shrink, Job::Least].map(|job| clip.smaller(job, None).unwrap());
            assert!(
                clip.bytes > light.bytes && light.bytes > medium.bytes && medium.bytes > least.bytes,
                "{light:?} {medium:?} {least:?}"
            );
            assert_eq!(light.side, clip.side(), "as sharp as it was");
            assert!(least.side <= 480);
        }
        // A recording of a screen: hardly anything is left to take away, and smaller nobody could read it.
        let done = Clip {
            bytes: 2_000_000,
            ..lean
        };
        for job in [Job::Light, Job::Shrink] {
            assert_eq!(done.smaller(job, None), None, "{job:?}");
        }
        assert_eq!(done.smaller(Job::Least, None).unwrap().side, 360);
        let still = Clip {
            bytes: 5_000_000,
            ..lean
        };
        assert_eq!(
            still.smaller(Job::Light, None),
            None,
            "no encoder gets that low at this size"
        );
        assert_eq!(still.smaller(Job::Shrink, None).unwrap().side, 540);
    }

    #[test]
    fn a_video_with_few_bits_is_not_blurred() {
        // A recording of a screen, sent through a chat app before.
        let sent = Clip {
            bytes: 24_369_163,
            seconds: 233.7,
            width: 1280,
            height: 672,
            fps: 60.0,
            sound: true,
        };
        let plan = sent.plan(Job::Shrink, None, 1.0).unwrap();
        assert_eq!((plan.width, plan.height, plan.fps), (1280, 672, 30.0));
        assert!(sent.smaller(Job::Shrink, None).unwrap().bytes < sent.bytes / 4 * 3);
        // More room never makes for a smaller picture.
        assert_eq!(sent.smaller(Job::Fit, Some(20_000_000)).unwrap().side, 672);
        let mut last = 0;
        for mb in 6..=22 {
            let side = sent.smaller(Job::Fit, Some(mb * 1_000_000)).unwrap().side;
            assert!(side >= last, "{mb} MB: {side} after {last}");
            last = side;
        }
        // From the web.
        for (width, height, rate) in [(1920, 1080, 4_000_000), (1280, 720, 2_000_000)] {
            let web = Clip {
                bytes: rate / 8 * 60,
                width,
                height,
                fps: 30.0,
                ..PHONE
            };
            let smaller = web.smaller(Job::Shrink, None).unwrap();
            assert_eq!(smaller.side, height);
            assert!(smaller.bytes < web.bytes / 100 * 55, "{smaller:?}");
        }
    }

    #[test]
    fn it_fits_in_any_size_from_the_least_on() {
        for seconds in [3.0, 60.0, 3600.0] {
            let clip = Clip { seconds, ..PHONE };
            let least = clip.least();
            assert_eq!(clip.smaller(Job::Fit, Some(least)).unwrap().side, 240);
            assert_eq!(clip.smaller(Job::Fit, Some(least / 10 * 9)), None);
            for bytes in [least, 2 * least, 5 * least] {
                assert!(clip.smaller(Job::Fit, Some(bytes)).unwrap().bytes <= bytes);
            }
        }
        // With room for it nothing is taken away from the picture.
        let roomy = Clip {
            width: 1920,
            height: 1080,
            ..PHONE
        };
        let plan = roomy.plan(Job::Fit, Some(150_000_000), 1.0).unwrap();
        assert_eq!((plan.height, plan.fps), (1080, 60.0));
    }
}
