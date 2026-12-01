// crates/audiolib-audio/src/waveform.rs
use crate::decoder::Decoder;
use crate::spectral::{SpectralAnalyzer, spectral_color};
use audiolib_core::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::UNIX_EPOCH,
};

const MAX_CACHE_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_CACHE_FILES: usize = 2_000;
const MAX_CACHE_TOTAL_BYTES: u64 = 256 * 1024 * 1024;
static CACHE_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Deterministic 64-bit FNV-1a hasher for persistent disk cache filenames.
struct Fnv1a64(u64);

impl Fnv1a64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;

    fn new() -> Self {
        Self(Self::OFFSET_BASIS)
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(Self::PRIME);
        }
    }

    fn write_u32(&mut self, value: u32) {
        self.write_bytes(&value.to_le_bytes());
    }

    fn write_u64(&mut self, value: u64) {
        self.write_bytes(&value.to_le_bytes());
    }

    fn write_u128(&mut self, value: u128) {
        self.write_bytes(&value.to_le_bytes());
    }

    fn finish(self) -> u64 {
        self.0
    }
}

/// Waveform algorithm/cache version; part of every cache key (and of the server's
/// waveform ETag), so a change invalidates cached peaks everywhere.
// Version 4 subtracts broadband energy and fades non-tonal peaks to black.
// Earlier concentration values and precomputed gray-noise colors are stale.
pub const CACHE_VERSION: u32 = 4;
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct WaveformRequest {
    pub samples_per_pixel: u32,
    pub start_frame: u64,
    pub end_frame: Option<u64>,
    pub include_colors: bool,
}
impl Default for WaveformRequest {
    fn default() -> Self {
        Self {
            samples_per_pixel: 512,
            start_frame: 0,
            end_frame: None,
            include_colors: true,
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WaveformPeak {
    pub min: f32,
    pub max: f32,
    pub rms: f32,
    pub color: Option<[u8; 3]>,
    /// Dominant source frequency, independent of audition Pitch and Rate.
    #[serde(default)]
    pub dominant_hz: f32,
    /// Dominant tonal energy after broadband-floor subtraction (0 = noise, 1 = tone).
    #[serde(default)]
    pub tonality: f32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WaveformData {
    pub sample_rate: u32,
    pub channels: u16,
    pub frames: u64,
    pub samples_per_pixel: u32,
    pub peaks: Vec<Vec<WaveformPeak>>,
}
#[derive(Serialize, Deserialize)]
struct Cache {
    version: u32,
    fingerprint: u64,
    waveform: WaveformData,
}

/// Stream per-channel peaks, retaining the final incomplete bucket and no full-file PCM.
pub fn waveform(path: &Path, request: WaveformRequest) -> Result<WaveformData> {
    waveform_with_cancel(path, request, &AtomicBool::new(false))
}
/// Cancellable variant for a latest-selection Waveform worker.
pub fn waveform_with_cancel(
    path: &Path,
    request: WaveformRequest,
    cancel: &AtomicBool,
) -> Result<WaveformData> {
    waveform_with_read_buffer(path, request, cancel, 0)
}
/// [`waveform_with_cancel`] reading a plain file through a `read_buffer`-byte buffer
/// (0 = unbuffered), for whole-file passes over slow network storage. The output is
/// identical to the unbuffered path.
pub fn waveform_with_read_buffer(
    path: &Path,
    request: WaveformRequest,
    cancel: &AtomicBool,
    read_buffer: usize,
) -> Result<WaveformData> {
    if request.samples_per_pixel == 0 {
        return Err(Error::Validation(
            "Waveform samples_per_pixel must be positive".into(),
        ));
    }
    waveform_from_decoder(
        Decoder::open_with_read_buffer(path, read_buffer)?,
        request,
        cancel,
    )
}
/// Decode a bounded Waveform from a single opened file. Returns the peaks and full
/// source frame count from that handle, including when its path is replaced.
pub fn waveform_file_range(
    mut file: fs::File,
    start: u64,
    end: Option<u64>,
    buckets: u32,
    colors: bool,
    cancel: &AtomicBool,
) -> Result<(WaveformData, u64)> {
    use std::io::Seek;
    file.rewind()?;
    let length = file.metadata()?.len();
    let info = crate::wav::read_info_reader(&mut file, length, false, false)?;
    let total = info.metadata.frames;
    let end = end.unwrap_or(total).min(total);
    if buckets == 0 {
        return Err(Error::Validation(
            "Waveform buckets must be positive".into(),
        ));
    }
    if start >= end {
        return Err(Error::Validation(format!(
            "The frame range {start}..{end} is empty for a file of {total} frames"
        )));
    }
    let request = WaveformRequest {
        samples_per_pixel: u32::try_from((end - start).div_ceil(u64::from(buckets)))
            .unwrap_or(u32::MAX),
        start_frame: start,
        end_frame: Some(end),
        include_colors: colors,
    };
    let decoder = Decoder::open_local_file(file, info)?;
    Ok((waveform_from_decoder(decoder, request, cancel)?, total))
}

/// Whole-file summary of `buckets` columns (`samples_per_pixel = ceil(frames / buckets)`,
/// at least 1) from a single open: the frame count comes from the decoder's own header
/// parse, which stops at the `data` chunk, so trailing chunks (ID3, SMED, iXML, ...) are
/// never read. Identical to probing first and calling [`waveform_with_read_buffer`].
pub fn summary_waveform_with_read_buffer(
    path: &Path,
    buckets: u32,
    cancel: &AtomicBool,
    read_buffer: usize,
) -> Result<WaveformData> {
    let decoder = Decoder::open_with_read_buffer(path, read_buffer)?;
    let samples_per_pixel = u32::try_from(
        decoder
            .info
            .metadata
            .frames
            .div_ceil(u64::from(buckets.max(1))),
    )
    .unwrap_or(u32::MAX)
    .max(1);
    waveform_from_decoder(
        decoder,
        WaveformRequest {
            samples_per_pixel,
            start_frame: 0,
            end_frame: None,
            include_colors: false,
        },
        cancel,
    )
}
fn waveform_from_decoder(
    mut decoder: Decoder,
    request: WaveformRequest,
    cancel: &AtomicBool,
) -> Result<WaveformData> {
    let metadata = decoder.info.metadata.clone();
    let end = request
        .end_frame
        .unwrap_or(metadata.frames)
        .min(metadata.frames);
    let start = request.start_frame.min(end);
    let frames = end - start;
    let bins = frames.div_ceil(u64::from(request.samples_per_pixel));
    if bins.saturating_mul(u64::from(metadata.channels)) > 4_000_000 {
        return Err(Error::Validation(
            "Waveform request exceeds 4 million peaks; increase samples_per_pixel".into(),
        ));
    }
    decoder.seek(start)?;
    let channels = usize::from(metadata.channels);
    let mut peaks = vec![Vec::with_capacity(bins as usize); channels];
    let mut min = vec![f32::INFINITY; channels];
    let mut max = vec![f32::NEG_INFINITY; channels];
    let mut sum = vec![0.0_f64; channels];
    let mut analyzer = request
        .include_colors
        .then(|| SpectralAnalyzer::new(metadata.sample_rate, channels));
    let mut features = if request.include_colors {
        vec![vec![FeatureAccumulator::default(); bins as usize]; channels]
    } else {
        Vec::new()
    };
    let mut processed = 0_u64;
    let mut count = 0_u32;
    let mut remaining = frames;
    while remaining > 0 {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let samples = decoder.read(remaining.min(4096) as usize)?;
        if samples.is_empty() {
            return Err(Error::Audio(
                "Unexpected end of WAV while computing Waveform".into(),
            ));
        }
        remaining -= (samples.len() / channels) as u64;
        for frame in samples.chunks_exact(channels) {
            for channel in 0..channels {
                let sample = frame[channel];
                min[channel] = min[channel].min(sample);
                max[channel] = max[channel].max(sample);
                sum[channel] += f64::from(sample) * f64::from(sample);
            }
            processed += 1;
            if let Some(analyzer) = &mut analyzer {
                analyzer.push(frame);
                collect_features(
                    analyzer,
                    processed,
                    request.samples_per_pixel,
                    &mut features,
                );
            }
            count += 1;
            if count == request.samples_per_pixel {
                flush(&mut peaks, &mut min, &mut max, &mut sum, count);
                count = 0;
            }
        }
    }
    if count > 0 {
        flush(&mut peaks, &mut min, &mut max, &mut sum, count);
    }
    if let Some(analyzer) = &mut analyzer {
        let zero = vec![0.0; channels];
        for _ in 0..analyzer.size() / 2 + analyzer.hop() {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            processed += 1;
            analyzer.push(&zero);
            collect_features(
                analyzer,
                processed,
                request.samples_per_pixel,
                &mut features,
            );
        }
        for (channel_peaks, channel_features) in peaks.iter_mut().zip(features) {
            let known: Vec<_> = channel_features
                .iter()
                .enumerate()
                .filter(|(_, value)| value.count > 0)
                .collect();
            let mut cursor = 0;
            for (index, peak) in channel_peaks.iter_mut().enumerate() {
                if known.is_empty() {
                    continue;
                }
                while cursor + 1 < known.len()
                    && known[cursor + 1].0.abs_diff(index) <= known[cursor].0.abs_diff(index)
                {
                    cursor += 1;
                }
                let (_, feature) = known[cursor];
                peak.dominant_hz = if feature.weight > 1e-12 {
                    (feature.log_hz / feature.weight).exp() as f32
                } else {
                    0.0
                };
                peak.tonality = feature.tonality / feature.count as f32;
                peak.color = Some(spectral_color(peak.dominant_hz, peak.tonality, 1.0, 0.38));
            }
        }
    }
    Ok(WaveformData {
        sample_rate: metadata.sample_rate,
        channels: metadata.channels,
        frames,
        samples_per_pixel: request.samples_per_pixel,
        peaks,
    })
}

#[derive(Clone, Copy, Default)]
struct FeatureAccumulator {
    log_hz: f64,
    weight: f64,
    tonality: f32,
    count: u32,
}

fn collect_features(
    analyzer: &mut SpectralAnalyzer,
    processed: u64,
    samples_per_pixel: u32,
    features: &mut [Vec<FeatureAccumulator>],
) {
    if !processed.is_multiple_of(analyzer.hop() as u64) || processed < analyzer.size() as u64 / 2 {
        return;
    }
    let index = ((processed - analyzer.size() as u64 / 2) / u64::from(samples_per_pixel)) as usize;
    for (channel, features) in features.iter_mut().enumerate() {
        if let Some(value) = features.get_mut(index) {
            let feature = analyzer.analyze(channel);
            // Random noise frequencies must not pull a brief tone's hue away
            // from its actual pitch when multiple windows share one pixel.
            let weight = f64::from(feature.tonality).powi(2);
            value.log_hz += f64::from(feature.frequency.max(1.0)).ln() * weight;
            value.weight += weight;
            value.tonality += feature.tonality;
            value.count += 1;
        }
    }
}

fn flush(
    peaks: &mut [Vec<WaveformPeak>],
    min: &mut [f32],
    max: &mut [f32],
    sum: &mut [f64],
    count: u32,
) {
    for channel in 0..peaks.len() {
        peaks[channel].push(WaveformPeak {
            min: min[channel],
            max: max[channel],
            rms: (sum[channel] / f64::from(count)).sqrt() as f32,
            ..Default::default()
        });
        min[channel] = f32::INFINITY;
        max[channel] = f32::NEG_INFINITY;
        sum[channel] = 0.0;
    }
}

/// Disk cache keyed by source identity/size/mtime, zoom request, and algorithm version.
pub fn cached_waveform(
    path: &Path,
    cache_dir: &Path,
    request: WaveformRequest,
) -> Result<WaveformData> {
    cached_waveform_with_cancel(path, cache_dir, request, &AtomicBool::new(false))
}
/// Cancellable fingerprinted cache lookup/generation.
pub fn cached_waveform_with_cancel(
    path: &Path,
    cache_dir: &Path,
    request: WaveformRequest,
    cancel: &AtomicBool,
) -> Result<WaveformData> {
    if cancel.load(Ordering::Relaxed) {
        return Err(Error::Cancelled);
    }
    let metadata = fs::metadata(path)?;
    let canonical = path.canonicalize()?;
    let canonical_bytes = canonical.as_os_str().as_encoded_bytes();
    let mut hasher = Fnv1a64::new();
    hasher.write_u64(canonical_bytes.len() as u64);
    hasher.write_bytes(canonical_bytes);
    hasher.write_u64(metadata.len());
    hasher.write_u128(
        metadata
            .modified()?
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
    );
    hasher.write_u32(CACHE_VERSION);
    hasher.write_u32(request.samples_per_pixel);
    hasher.write_u64(request.start_frame);
    match request.end_frame {
        Some(end) => {
            hasher.write_bytes(&[1]);
            hasher.write_u64(end);
        }
        None => hasher.write_bytes(&[0]),
    }
    hasher.write_bytes(&[u8::from(request.include_colors)]);
    let fingerprint = hasher.finish();
    let cache_path = cache_dir.join(format!("{fingerprint:016x}.json"));
    if let Ok(cache_meta) = fs::metadata(&cache_path)
        && cache_meta.is_file()
        && cache_meta.len() <= MAX_CACHE_FILE_BYTES
        && let Ok(bytes) = fs::read(&cache_path)
        && let Ok(mut cache) = serde_json::from_slice::<Cache>(&bytes)
        && cache.version == CACHE_VERSION
        && cache.fingerprint == fingerprint
    {
        // Frequency/tonality remain valid when only the display palette changes.
        // Refresh derived RGB without decoding the source or rebuilding its FFT.
        for peak in cache.waveform.peaks.iter_mut().flatten() {
            if peak.color.is_some() {
                peak.color = Some(spectral_color(peak.dominant_hz, peak.tonality, 1.0, 0.38));
            }
        }
        return Ok(cache.waveform);
    }
    let waveform = waveform_with_cancel(path, request, cancel)?;
    fs::create_dir_all(cache_dir)?;
    let seq = CACHE_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp = cache_dir.join(format!(
        "{fingerprint:016x}.{}.{seq}.tmp",
        std::process::id(),
    ));
    let data = serde_json::to_vec(&Cache {
        version: CACHE_VERSION,
        fingerprint,
        waveform: waveform.clone(),
    })
    .map_err(|error| Error::Audio(error.to_string()))?;
    let write_result = (|| -> std::io::Result<()> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(&data)?;
        Ok(())
    })();
    if let Err(error) = write_result {
        let _ = fs::remove_file(&temp);
        return Err(error.into());
    }
    if fs::rename(&temp, &cache_path).is_err() {
        let _ = fs::remove_file(&temp);
    } else {
        prune_cache_dir(cache_dir, &cache_path);
    }
    Ok(waveform)
}

/// Best-effort bounded eviction: when the waveform cache directory exceeds file-count or
/// byte limits, remove the oldest `.json` cache entries (never the just-written entry).
fn prune_cache_dir(cache_dir: &Path, keep: &Path) {
    prune_to_limits(cache_dir, keep, MAX_CACHE_FILES, MAX_CACHE_TOTAL_BYTES);
}

fn prune_to_limits(cache_dir: &Path, keep: &Path, max_files: usize, max_bytes: u64) {
    let Ok(entries) = fs::read_dir(cache_dir) else {
        return;
    };
    let mut files = Vec::new();
    let mut total_bytes = 0u64;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|name| name.to_str()) else {
            continue;
        };
        if stem.len() != 16
            || !stem
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            continue;
        }
        let Ok(fingerprint) = u64::from_str_radix(stem, 16) else {
            continue;
        };
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let len = meta.len();
        let modified = meta.modified().unwrap_or(UNIX_EPOCH);
        total_bytes = total_bytes.saturating_add(len);
        files.push((path, len, modified, fingerprint));
    }
    let mut total_files = files.len();
    if total_files <= max_files && total_bytes <= max_bytes {
        return;
    }
    files.sort_by_key(|(_, _, modified, _)| *modified);
    for (path, len, _, fingerprint) in files {
        if total_files <= max_files && total_bytes <= max_bytes {
            break;
        }
        if path == keep {
            continue;
        }
        // Confirm the header produced by our serializer before evicting from a
        // caller-supplied directory. Only potential victims need a content read.
        if owns_cache_entry(&path, fingerprint) && fs::remove_file(&path).is_ok() {
            total_files = total_files.saturating_sub(1);
            total_bytes = total_bytes.saturating_sub(len);
        }
    }
}

fn owns_cache_entry(path: &Path, fingerprint: u64) -> bool {
    let Ok(file) = fs::File::open(path) else {
        return false;
    };
    let mut header = Vec::new();
    if file.take(96).read_to_end(&mut header).is_err() {
        return false;
    }
    let Some((version, fields)) = header
        .strip_prefix(br#"{"version":"#)
        .and_then(|rest| std::str::from_utf8(rest).ok())
        .and_then(|rest| rest.split_once(','))
    else {
        return false;
    };
    version
        .parse::<u32>()
        .is_ok_and(|v| (1..=CACHE_VERSION).contains(&v))
        && fields.starts_with(&format!(r#""fingerprint":{fingerprint},"waveform":{{"#))
}

#[cfg(test)]
mod eviction_tests {
    use super::*;

    #[test]
    fn evicts_only_owned_waveforms_and_retains_current_entry() {
        let dir = tempfile::tempdir().unwrap();
        let entry = |id| dir.path().join(format!("{id:016x}.json"));
        for (id, version) in [
            (1, CACHE_VERSION),
            (2, CACHE_VERSION),
            (4, CACHE_VERSION - 1),
        ] {
            fs::write(
                entry(id),
                format!(r#"{{"version":{version},"fingerprint":{id},"waveform":{{}}}}"#),
            )
            .unwrap();
        }
        let settings = dir.path().join("settings.json");
        fs::write(&settings, "{}").unwrap();
        fs::write(entry(3), "unrelated file").unwrap();
        prune_to_limits(dir.path(), &entry(2), 0, 0);
        assert!(!entry(1).exists() && !entry(4).exists());
        assert!(entry(2).is_file() && entry(3).is_file() && settings.is_file());
    }
}
