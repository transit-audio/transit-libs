use crate::{Limits, Read, fault};

/// Parsed native stream declarations, with unknown fields distinguished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreamInfo {
    min: u16,
    max: u16,
    small: u32,
    large: u32,
    channels: u8,
    bits: u8,
    rate: u32,
    total: u64,
    digest: [u8; 16],
}
impl StreamInfo {
    /// Channel count.
    pub fn channels(self) -> u8 {
        self.channels
    }
    /// Signed code width.
    pub fn bits(self) -> u8 {
        self.bits
    }
    /// Sample rate in Hz.
    pub fn rate(self) -> u32 {
        self.rate
    }
    /// Declared samples per channel if known.
    pub fn total(self) -> Option<u64> {
        (self.total != 0).then_some(self.total)
    }
    /// Lower bound on nonfinal samples per channel.
    pub fn min_block(self) -> u16 {
        self.min
    }
    /// Upper bound on samples per channel.
    pub fn max_block(self) -> u16 {
        self.max
    }
    /// Declared lower frame size bound in bytes if known.
    pub fn min_frame(self) -> Option<u32> {
        (self.small != 0).then_some(self.small)
    }
    /// Declared upper frame size bound in bytes if known.
    pub fn max_frame(self) -> Option<u32> {
        (self.large != 0).then_some(self.large)
    }
    /// Raw unverified audio digest if present.
    pub fn digest(self) -> Option<[u8; 16]> {
        (self.digest != [0; 16]).then_some(self.digest)
    }
}

fn uint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0, |acc, &x| (acc << 8) | u64::from(x))
}

fn signature(b: &[u8], extent: Option<u64>) -> Read<()> {
    if b.starts_with(b"fLaC") {
        return Ok(());
    }
    let rule = if b.starts_with(b"OggS") {
        "N.Container"
    } else if b.len() >= 2 && b[0] == 255 && b[1] & 254 == 248 {
        "N.Foreign"
    } else if b.len() >= 10
        && b.starts_with(b"ID3")
        && (2..=4).contains(&b[3])
        && b[4] != 255
        && b[5] & (255 >> b[3]) == 0
        && b[6..10].iter().all(|x| *x < 128)
    {
        let n = b[6..10].iter().fold(0u64, |v, &x| (v << 7) | u64::from(x));
        let end = 10 + n + if b[3] == 4 && b[5] & 16 != 0 { 10 } else { 0 };
        if let Some(size) = extent
            && end > size
        {
            return Err(fault("X.Truncated", size, 0));
        }
        return Err(crate::Fault { declared: Some(end), ..fault("N.LeadingTag", 0, 0) });
    } else if b.len() < 4 || (b.starts_with(b"ID3") && b.len() < 10) {
        return Err(fault("X.Truncated", b.len() as u64, 0));
    } else {
        "N.Magic"
    };
    Err(fault(rule, 0, 0))
}

/// Parse just the marker and first metadata block. Bytes after 42 are ignored.
pub fn prefix42(bytes: &[u8]) -> Read<StreamInfo> {
    let b = &bytes[..bytes.len().min(42)];
    signature(b, None)?;
    if b.len() < 8 {
        return Err(fault("X.Truncated", b.len() as u64, 0));
    }
    match b[4] & 127 {
        0 => (),
        127 => return Err(fault("M.Type127", 4, 1)),
        _ => return Err(fault("M.First", 4, 1)),
    }
    if uint(&b[5..8]) != 34 {
        return Err(fault("M.InfoLength", 5, 0));
    }
    if b.len() < 42 {
        return Err(fault("X.Truncated", b.len() as u64, 0));
    }
    let min = uint(&b[8..10]) as u16;
    let max = uint(&b[10..12]) as u16;
    if min < 16 || min > max {
        return Err(fault("M.BlockRange", if min < 16 { 8 } else { 10 }, 0));
    }
    let small = uint(&b[12..15]) as u32;
    let large = uint(&b[15..18]) as u32;
    if large != 0 && small > large {
        return Err(fault("M.FrameRange", 15, 0));
    }
    let packed = uint(&b[18..26]);
    let rate = (packed >> 44) as u32;
    if rate == 0 {
        return Err(fault("U.NonAudio", 18, 0));
    }
    let bits = ((packed >> 36) & 31) as u8 + 1;
    if bits < 4 {
        return Err(fault("M.Depth", 20, 7));
    }
    let mut digest = [0; 16];
    digest.copy_from_slice(&b[26..42]);
    Ok(StreamInfo { min, max, small, large, channels: ((packed >> 41) & 7) as u8 + 1, bits, rate, total: packed & 0xfffffffff, digest })
}

/// Metadata payload location excluding its header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// Absolute start.
    pub offset: u64,
    /// Payload size in bytes.
    pub len: u32,
}

/// Result of supplying a header window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inspect {
    /// Supply this complete window next.
    Read {
        /// Absolute position.
        offset: u64,
        /// Required bytes.
        len: usize,
    },
    /// All metadata headers have been checked.
    Done {
        /// Stream declarations.
        info: StreamInfo,
        /// Start of audio.
        audio: u64,
    },
}

/// Metadata walker. Skips all payloads except STREAMINFO.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inspection {
    extent: u64,
    limits: Limits,
    next: u64,
    count: u32,
    table: Option<Span>,
    tags: Option<Span>,
    info: Option<StreamInfo>,
    last: bool,
}
impl Inspection {
    /// Start at the marker in a stream of known byte length.
    pub fn new(extent: u64, limits: Limits) -> Self {
        Self { extent, limits, next: 0, count: 0, table: None, tags: None, info: None, last: false }
    }
    /// Number of accepted blocks.
    pub fn blocks(&self) -> u32 {
        self.count
    }
    /// Header-window bytes consumed, including the marker and STREAMINFO.
    pub fn inspected_bytes(&self) -> u64 {
        if self.count == 0 { 0 } else { 38 + 4 * u64::from(self.count) }
    }
    /// Accepted metadata span, including skipped payloads.
    pub fn metadata_bytes(&self) -> u64 {
        self.next.saturating_sub(4)
    }
    /// Unassessed seek table, if encountered.
    pub fn table(&self) -> Option<Span> {
        self.table
    }
    /// Comment payload, if encountered.
    pub fn comment(&self) -> Option<Span> {
        self.tags
    }

    fn window(&self) -> Read<Inspect> {
        if let Some(info) = self.info
            && self.last
        {
            return Ok(Inspect::Done { info, audio: self.next });
        }
        let len = if self.next == 0 { 42 } else { 4 };
        self.check_end(len)?;
        Ok(Inspect::Read { offset: self.next, len: len as usize })
    }
    fn check_end(&self, n: u64) -> Read<u64> {
        if n > self.extent - self.next {
            return Err(fault("X.Truncated", self.extent, 0));
        }
        let end = self.next + n;
        if end - 4 > self.limits.metadata_bytes || self.count >= self.limits.metadata_blocks {
            return Err(crate::limited(
                self.next.max(4),
                0,
                if end - 4 > self.limits.metadata_bytes { crate::Counter::MetadataBytes } else { crate::Counter::MetadataBlocks },
            ));
        }
        Ok(end)
    }
    /// Supply the requested bytes, initially from zero. A short window returns
    /// the same request. Extra bytes are ignored.
    pub fn step(&mut self, bytes: &[u8]) -> Read<Inspect> {
        if self.next == 0 && (self.extent < 42 || bytes.len() >= 42) {
            let b = &bytes[..bytes.len().min(self.extent.min(42) as usize)];
            if b.len() >= 2 {
                signature(b, Some(self.extent))?;
            }
        }
        if self.next == 0 && self.extent >= 42 && bytes.len() >= 42 {
            let info = prefix42(bytes)?;
            self.check_end(42)?;
            self.info = Some(info);
            self.last = bytes[4] & 128 != 0;
            self.next = 42;
            self.count = 1;
            return self.window();
        }
        let request = self.window()?;
        let Inspect::Read { len, .. } = request else {
            return Ok(request);
        };
        if bytes.len() < len {
            return Ok(request);
        }
        {
            let kind = bytes[0] & 127;
            let size = uint(&bytes[1..4]) as u32;
            let rule = match kind {
                0 => Some("M.DuplicateInfo"),
                2 if size < 4 => Some("M.Application"),
                3 if self.table.is_some() => Some("T.DuplicateTable"),
                4 if self.tags.is_some() => Some("M.DuplicateTags"),
                127 => Some("M.Type127"),
                _ => None,
            };
            if let Some(id) = rule {
                return Err(if kind == 2 { fault(id, self.next + 1, 0) } else { fault(id, self.next, 1) });
            }
            let end = self.check_end(4 + u64::from(size))?;
            let span = Some(Span { offset: self.next + 4, len: size });
            if kind == 3 {
                self.table = span
            }
            if kind == 4 {
                self.tags = span
            }
            self.last = bytes[0] & 128 != 0;
            self.next = end;
        }
        self.count += 1;
        self.window()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Payload<'a> {
    data: &'a [u8],
    pos: usize,
    base: u64,
    rule: &'static str,
}
impl<'a> Payload<'a> {
    fn at(self) -> u64 {
        self.base + self.pos as u64
    }
    fn take(&mut self, n: usize) -> Read<&'a [u8]> {
        if n > self.data.len() - self.pos {
            return Err(fault(self.rule, self.at(), 0));
        }
        let start = self.pos;
        self.pos += n;
        Ok(&self.data[start..self.pos])
    }
    fn length(&mut self) -> Read<usize> {
        let b = self.take(4)?;
        let n = if self.rule == "M.Tags" { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } else { uint(b) as u32 };
        usize::try_from(n).map_err(|_| fault("M.Extent", self.at() - 4, 0))
    }
    fn sized(&mut self) -> Read<&'a [u8]> {
        let at = self.at();
        let n = self.length()?;
        self.take(n).map_err(|_| fault(self.rule, at, 0))
    }
    fn string(&mut self) -> Read<&'a str> {
        let start = self.at() + 4;
        core::str::from_utf8(self.sized()?).map_err(|e| fault("M.Tags", start + e.valid_up_to() as u64, 0))
    }
    fn field(&mut self) -> Read<(&'a str, &'a str)> {
        let start = self.at() + 4;
        let text = self.string()?;
        let (key, value) = text.split_once('=').ok_or(fault("M.Tags", start, 0))?;
        if let Some(i) = key.bytes().position(|c| !(32..=126).contains(&c)) {
            return Err(fault("M.Tags", start + i as u64, 0));
        }
        Ok((key, value))
    }
    fn finish(self) -> Read<()> {
        if self.pos != self.data.len() {
            return Err(fault(self.rule, self.at(), 0));
        }
        Ok(())
    }
    fn picture(mut self, icons: &mut u8) -> Read<()> {
        let ty = uint(self.take(4)?);
        if ty == 1 || ty == 2 {
            let bit = 1 << ty;
            if *icons & bit != 0 {
                return Err(fault("M.Icon", self.base, 0));
            }
            *icons |= bit;
        }
        self.sized()?;
        self.sized()?;
        self.take(16)?;
        self.sized()?;
        self.finish()
    }
}

/// Validated, ordered, duplicate-preserving iterator of (name, value) pairs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tags<'a> {
    cursor: Payload<'a>,
    vendor: &'a str,
}
impl<'a> Tags<'a> {
    /// Validate one exact comment payload. Fault offsets start at its first byte.
    pub fn new(payload: &'a [u8]) -> Read<Self> {
        Self::parse(payload, 0)
    }
    fn parse(data: &'a [u8], base: u64) -> Read<Self> {
        if data.len() > 0xffffff {
            return Err(fault("M.Extent", base, 0));
        }
        let mut p = Payload { data, pos: 0, base, rule: "M.Tags" };
        let vendor = p.string()?;
        let count = p.length()?;
        let cursor = p;
        for _ in 0..count {
            p.field()?;
        }
        p.finish()?;
        Ok(Self { cursor, vendor })
    }
    /// Vendor text.
    pub fn vendor(&self) -> &'a str {
        self.vendor
    }
    /// First matching value in the remaining fields, ignoring ASCII case.
    pub fn lookup(mut self, name: &str) -> Option<&'a str> {
        self.find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v)
    }
    /// Uninterpreted first remaining channel mask value.
    pub fn raw_mask(self) -> Option<&'a str> {
        self.lookup("WAVEFORMATEXTENSIBLE_CHANNEL_MASK")
    }
}
impl Tags<'_> {
    /// Return a copy positioned just after the field count.
    pub(crate) fn rewound(mut self) -> Self {
        self.cursor.pos = 8 + self.vendor().len();
        self
    }
}

impl<'a> Iterator for Tags<'a> {
    type Item = (&'a str, &'a str);
    fn next(&mut self) -> Option<Self::Item> {
        if self.cursor.pos == self.cursor.data.len() {
            return None;
        }
        self.cursor.field().ok()
    }
}

/// Check all metadata headers, padding, comments and picture extents. Skips
/// application data, cue bodies, table contents, unknown payloads and audio.
pub fn validate_metadata(bytes: &[u8], limits: Limits) -> Read<()> {
    let mut scan = Inspection::new(bytes.len() as u64, limits);
    let mut next = scan.step(bytes)?;
    let mut icons = 0;
    while let Inspect::Read { offset, .. } = next {
        let b = &bytes[offset as usize..];
        next = scan.step(b)?;
        let data = &b[4..(scan.next - offset) as usize];
        let base = offset + 4;
        match b[0] & 127 {
            1 => {
                if let Some(i) = data.iter().position(|&x| x != 0) {
                    return Err(fault("M.Padding", base + i as u64, data[i].leading_zeros() as u8));
                }
            }
            4 => {
                Tags::parse(data, base)?;
            }
            6 => Payload { data, pos: 0, base, rule: "M.Picture" }.picture(&mut icons)?,
            _ => (),
        }
    }
    Ok(())
}
