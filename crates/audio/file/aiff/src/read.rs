use super::*;
pub use transit_audio_pcm::ChannelReport;

/// Raw samples in interleaved channel order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sample {
    Signed(i32),
    Float32(u32),
    Float64(u64),
}

/// Policy for unused low bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Padding {
    Warn,
    Reject,
}

/// Zero-based sample coordinate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Location {
    pub frame: u32,
    pub channel: u16,
}

/// Exact progress, including any bytes retained for an unfinished frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    /// Input bytes consumed by this call, including partial frames.
    pub consumed: usize,
    /// Complete interleaved frames delivered by this call. Multiply by
    /// the channel count to advance a destination indexed in samples.
    pub produced_frames: usize,
    pub next_frame: u32,
    pub need: Option<Need>,
    /// First noncanonical sample encountered since creation, including seeks.
    pub warning: Option<Location>,
}

/// A rejected frame stays buffered. Seek to discard it or retry elsewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadError {
    Input(Error),
    Noncanonical(Location),
}

/// Incremental decoder. Caller supplies at least one frame of byte scratch.
/// Scratch is private working storage while borrowed. Its contents after
/// release are unspecified, including after failed or partial reads.
/// Use [Reader::progress] also after failure to recover the completed prefix.
/// Stale windows and seeks leave progress, storage and usage unchanged.
/// Matching windows and seeks cost one step plus one unit per input byte.
/// Strict rejection caches its location until a successful seek, so a retry
/// costs one window step without repeating sample validation.
pub struct Reader<'a> {
    layout: &'a Layout,
    scratch: &'a mut [u8],
    padding: Padding,
    meter: Meter,
    start: u64,
    frame: u32,
    fill: usize,
    consumed: usize,
    produced: usize,
    warning: Option<Location>,
    rejected: Option<Location>,
}

impl<'a> Reader<'a> {
    /// Starts a new access budget. No bytes are processed on construction failure.
    pub fn new(layout: &'a Layout, revision: Revision, padding: Padding, limits: Limits, scratch: &'a mut [u8]) -> Result<Self> {
        layout.revision().check(revision)?;
        let mut meter = Meter::new(limits);
        meter.channels(layout.channels.into())?;
        meter.frames(layout.frames.into())?;
        meter.extent(layout.form_end)?;
        let width = layout.sample_bytes;
        let bits = layout.precision;
        if layout.channels == 0
            || width != bits.div_ceil(8)
            || layout.stride != u32::from(width) * u32::from(layout.channels)
            || !match layout.encoding {
                Encoding::Float32 => bits == 32,
                Encoding::Float64 => bits == 64,
                _ => (1..=32).contains(&bits),
            }
        {
            return Err(Error::Shape);
        }
        let start = layout.sound.as_ref().map_or(layout.form_end, |s| s.audio.start);
        let end = add(start, u64::from(layout.stride) * u64::from(layout.frames))?;
        if end > layout.form_end || layout.sound.as_ref().is_none_or(|s| s.audio.end != end) && layout.frames != 0 {
            return Err(Error::Shape);
        }
        let required = u64::from(layout.stride);
        meter.scratch(required)?;
        if (scratch.len() as u64) < required {
            return Err(Error::Capacity { required });
        }
        Ok(Self {
            layout,
            scratch: &mut scratch[..required as usize],
            padding,
            meter,
            start,
            frame: 0,
            fill: 0,
            consumed: 0,
            produced: 0,
            warning: None,
            rejected: None,
        })
    }

    pub fn usage(&self) -> Resources {
        self.meter.used
    }

    // Construction checked the entire audio extent. A frame index through
    // the end sentinel and any buffered prefix stay within that extent.
    fn next_byte(&self) -> u64 {
        self.start + u64::from(self.frame) * u64::from(self.layout.stride) + self.fill as u64
    }

    /// Source bytes and destination frames from the last read or seek,
    /// including failed calls that reset the counts. Stale input preserves
    /// both counts. A matching revision seek resets both to zero.
    pub fn progress(&self) -> Progress {
        let need = (self.frame < self.layout.frames).then(|| Need { offset: self.next_byte(), bytes: (self.scratch.len() - self.fill) as u64 });
        Progress { consumed: self.consumed, produced_frames: self.produced, next_frame: self.frame, need, warning: self.warning }
    }

    /// Seek to a frame start or the position just past the last frame.
    /// Charge cumulative skipped bytes in either direction from the next
    /// unread byte, after any partial or rejected frame bytes already staged.
    /// A successful seek discards those bytes. Failure preserves the cursor,
    /// buffered data, rejection and skipped total. Only attempts with a
    /// matching revision cost work.
    pub fn seek(&mut self, revision: Revision, frame: u32) -> Result<Progress> {
        self.layout.revision().check(revision)?;
        self.produced = 0;
        self.consumed = 0;
        self.meter.step()?;
        if frame > self.layout.frames {
            return Err(Error::Shape);
        }
        let target = add(self.start, u64::from(frame) * u64::from(self.layout.stride))?;
        let distance = target.abs_diff(self.next_byte());
        self.meter.skipped(add(self.meter.used.skipped, distance)?)?;
        self.frame = frame;
        self.fill = 0;
        self.rejected = None;
        Ok(self.progress())
    }

    // Padding-free contiguous reporting. A partial frame or a tight
    // budget retains incremental progress and error ordering.
    fn reported_prefix<'b>(&mut self, bytes: &[u8], out: &'b mut [Sample], reports: &mut [ChannelReport]) -> &'b mut [Sample] {
        let stride = self.scratch.len();
        let channels = reports.len();
        let frames = (bytes.len() / stride).min(out.len() / channels).min((self.layout.frames - self.frame) as usize);
        if frames == 0
            || self.fill != 0
            || !matches!((self.layout.encoding, self.layout.precision), (Encoding::SignedBig, 24) | (Encoding::Float32, 32))
        {
            return out;
        }
        let n = frames * stride;
        let samples = frames * channels;
        let mut meter = self.meter;
        if meter.examine(n as u64).is_err() || add(meter.used.work, samples as u64).and_then(|v| meter.work(v)).is_err() {
            return out;
        }
        let (dst, tail) = out.split_at_mut(samples);
        let src = &bytes[..n];
        let mut frame = u64::from(self.frame);
        if self.layout.encoding == Encoding::Float32 {
            for (input, output) in src.as_chunks::<4>().0.chunks_exact(channels).zip(dst.chunks_exact_mut(channels)) {
                for ((word, slot), r) in input.iter().zip(output).zip(&mut *reports) {
                    let bits = u32::from_be_bytes(*word);
                    *slot = Sample::Float32(bits);
                    let value = f32::from_bits(bits);
                    r.observe_source(frame, if value.is_finite() { f64::from(value) } else { f64::NAN });
                }
                frame += 1;
            }
        } else {
            for (input, output) in src.as_chunks::<3>().0.chunks_exact(channels).zip(dst.chunks_exact_mut(channels)) {
                for ((&[a, b, c], slot), r) in input.iter().zip(output).zip(&mut *reports) {
                    let code = i32::from_be_bytes([a, b, c, 0]) >> 8;
                    *slot = Sample::Signed(code);
                    r.observe_source(frame, f64::from(code) / 8_388_608.);
                }
                frame += 1;
            }
        }
        self.scratch.copy_from_slice(&src[n - stride..]);
        self.meter = meter;
        self.frame += frames as u32;
        self.produced = frames;
        self.consumed = n;
        tail
    }

    // Called only for padding-free formats. Complete a staged frame first,
    // then decode a whole contiguous prefix with the same specialized loop.
    // Return the untouched destination suffix to the incremental decoder.
    fn contiguous<'b>(
        &mut self,
        bytes: &[u8],
        mut out: &'b mut [Sample],
        channels: usize,
        decode: impl Fn(&[u8], &mut [Sample]),
    ) -> core::result::Result<&'b mut [Sample], ReadError> {
        let stride = self.scratch.len();
        if self.fill != 0 {
            let missing = stride - self.fill;
            if bytes.len() < missing {
                return Ok(out);
            }
            self.meter.examine(missing as u64).map_err(ReadError::Input)?;
            self.scratch[self.fill..].copy_from_slice(&bytes[..missing]);
            let (first, tail) = out.split_at_mut(channels);
            decode(self.scratch, first);
            self.fill = 0;
            self.frame += 1;
            self.produced = 1;
            self.consumed = missing;
            out = tail;
        }
        let bytes = &bytes[self.consumed..];
        let frames = (bytes.len() / stride).min(out.len() / channels).min(usize::try_from(self.layout.frames - self.frame).unwrap_or(usize::MAX));
        if frames == 0 {
            return Ok(out);
        }
        let n = frames * stride;
        // Probe on a copy. If the budget runs out, the incremental decoder
        // must still deliver each affordable frame before reporting failure.
        let mut meter = self.meter;
        if meter.examine(n as u64).is_err() {
            return Ok(out);
        }
        let src = &bytes[..n];
        let (dst, tail) = out.split_at_mut(frames * channels);
        decode(src, dst);
        // Preserve the final scratch contents observable after dropping Reader.
        self.scratch.copy_from_slice(&src[n - stride..]);
        self.meter = meter;
        self.frame += frames as u32;
        self.produced += frames;
        self.consumed += n;
        Ok(tail)
    }

    /// Destination must hold a positive whole number of frames, measured in
    /// samples. Set `eof` only when this window ends at physical EOF.
    /// Truncation can be reported after delivering complete frames.
    /// A full destination leaves remaining input unconsumed.
    pub fn read(&mut self, window: Window<'_>, eof: bool, out: &mut [Sample]) -> core::result::Result<Progress, ReadError> {
        self.decode::<false>(window, eof, out, &mut [])
    }

    /// Read raw samples and observe the complete delivered prefix per channel.
    /// Require one report per channel. Stale input, a wrong report count or
    /// insufficient work to clear reports preserves reports and progress.
    /// Otherwise reports
    /// are overwritten, including on error. See [Reader::progress] for delivery.
    /// Zero examined means unexamined. Positions are absolute. No narrowing.
    /// Charge one extra work unit per channel to clear and per sample observed.
    ///
    /// ```
    /// use transit_audio_file_aiff::{ChannelReport, Reader, ReadError, Sample, Window};
    /// fn mono(reader: &mut Reader<'_>, window: Window<'_>) -> Result<ChannelReport, ReadError> {
    ///     let mut reports = [ChannelReport::default()];
    ///     let mut samples = [Sample::Signed(0); 64];
    ///     reader.read_with_report(window, false, &mut samples, &mut reports)?;
    ///     Ok(reports[0])
    /// }
    /// ```
    pub fn read_with_report(
        &mut self,
        window: Window<'_>,
        eof: bool,
        out: &mut [Sample],
        reports: &mut [ChannelReport],
    ) -> core::result::Result<Progress, ReadError> {
        self.decode::<true>(window, eof, out, reports)
    }

    #[inline(always)]
    fn decode<const REPORT: bool>(
        &mut self,
        window: Window<'_>,
        eof: bool,
        out: &mut [Sample],
        reports: &mut [ChannelReport],
    ) -> core::result::Result<Progress, ReadError> {
        self.layout.revision().check(window.revision).map_err(ReadError::Input)?;
        if REPORT {
            if reports.len() != usize::from(self.layout.channels) {
                return Err(ReadError::Input(Error::Shape));
            }
            let required = add(self.meter.used.work, reports.len() as u64).map_err(ReadError::Input)?;
            self.meter.work(required).map_err(ReadError::Input)?;
            reports.fill(ChannelReport::default());
        }
        let Window { at: offset, bytes, .. } = window;
        self.consumed = 0;
        self.produced = 0;
        self.meter.window(bytes.len() as u64).map_err(ReadError::Input)?;
        if let Some(loc) = self.rejected {
            return Err(ReadError::Noncanonical(loc));
        }
        let Some(need) = self.progress().need else {
            return Ok(self.progress());
        };
        if need.offset != offset {
            return Err(ReadError::Input(Error::WrongOffset { expected: need.offset }));
        }
        add(offset, bytes.len() as u64).map_err(ReadError::Input)?;
        let channels = usize::from(self.layout.channels);
        if out.len() < channels {
            return Err(ReadError::Input(Error::Capacity { required: channels as u64 }));
        }
        if !out.len().is_multiple_of(channels) {
            return Err(ReadError::Input(Error::Shape));
        }
        let remaining = match (self.layout.encoding, self.layout.precision) {
            _ if REPORT => self.reported_prefix(bytes, out, reports),
            (Encoding::SignedBig, 24) => self.contiguous(bytes, out, channels, |src, dst| {
                for (slot, &[a, b, c]) in dst.iter_mut().zip(src.as_chunks::<3>().0) {
                    *slot = Sample::Signed(i32::from_be_bytes([a, b, c, 0]) >> 8);
                }
            })?,
            (Encoding::Float32, 32) => self.contiguous(bytes, out, channels, |src, dst| {
                for (slot, &word) in dst.iter_mut().zip(src.as_chunks::<4>().0) {
                    *slot = Sample::Float32(u32::from_be_bytes(word));
                }
            })?,
            _ => out,
        };
        let width = usize::from(self.layout.sample_bytes);
        let shift = 8 * self.layout.sample_bytes - self.layout.precision;
        let little = self.layout.encoding == Encoding::SignedLittle;
        let low = if little { 0 } else { width - 1 };
        for dest in remaining.chunks_exact_mut(channels) {
            if self.frame == self.layout.frames {
                break;
            }
            let n = (bytes.len() - self.consumed).min(self.scratch.len() - self.fill);
            // Before taking the last fragment, ensure we can also classify it.
            // A strict padding refusal spends the bytes but no classification.
            let classification = if REPORT && self.fill + n == self.scratch.len() {
                let mut reserved = self.meter;
                let required = add(reserved.used.work, n as u64 + channels as u64).map_err(ReadError::Input)?;
                reserved.work(required).map_err(ReadError::Input)?;
                Some(required)
            } else {
                None
            };
            self.meter.examine(n as u64).map_err(ReadError::Input)?;
            self.scratch[self.fill..self.fill + n].copy_from_slice(&bytes[self.consumed..self.consumed + n]);
            self.fill += n;
            self.consumed += n;
            if self.fill < self.scratch.len() {
                break;
            }
            if shift != 0
                && let Some(channel) = self.scratch.chunks_exact(width).position(|s| s[low] & ((1 << shift) - 1) != 0)
            {
                let loc = Location { frame: self.frame, channel: channel as u16 };
                self.warning.get_or_insert(loc);
                if self.padding == Padding::Reject {
                    self.rejected = Some(loc);
                    return Err(ReadError::Noncanonical(loc));
                }
            }
            if let Some(charged) = classification {
                self.meter.used.work = charged;
            }
            let mut observations = reports.iter_mut();
            for (slot, src) in dest.iter_mut().zip(self.scratch.chunks_exact(width)) {
                // Visit the most significant byte first in either file order.
                let push = |word: u64, &byte: &u8| (word << 8) | u64::from(byte);
                let word = if little { src.iter().rev().fold(0, push) } else { src.iter().fold(0, push) };
                *slot = match self.layout.encoding {
                    Encoding::Float32 => Sample::Float32(word as u32),
                    Encoding::Float64 => Sample::Float64(word),
                    _ => Sample::Signed(((word as i32) << (32 - width * 8)) >> (32 - self.layout.precision)),
                };
                if REPORT && let Some(report) = observations.next() {
                    let source = match *slot {
                        Sample::Signed(code) => f64::from(code) / f64::from(1_u32 << (self.layout.precision - 1)),
                        Sample::Float32(bits) => {
                            let value = f32::from_bits(bits);
                            if value.is_finite() { f64::from(value) } else { f64::NAN }
                        }
                        Sample::Float64(bits) => f64::from_bits(bits),
                    };
                    report.observe_source(self.frame.into(), source);
                }
            }
            self.fill = 0;
            self.frame += 1;
            self.produced += 1;
        }
        let p = self.progress();
        if eof
            && self.consumed == bytes.len()
            && let Some(missing) = p.need
        {
            return Err(ReadError::Input(Error::Truncated(missing)));
        }
        Ok(p)
    }
}
