//! Pass a local AIFF or AIFF-C file path to inspect it and print the first frame.
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use transit_audio_file_aiff::{Inspector, Limits, Need, Padding, Reader, Sample, SizeMode};

fn fetch(file: &mut File, need: Need, buf: &mut [u8]) -> Result<usize, String> {
    file.seek(SeekFrom::Start(need.offset)).map_err(|e| format!("Seek failed at {} with {e}", need.offset))?;
    let n = need.bytes.min(buf.len() as u64) as usize;
    file.read(&mut buf[..n]).map_err(|e| format!("Read failed at {} with {e}", need.offset))
}

fn main() -> Result<(), String> {
    let path = std::env::args_os().nth(1).ok_or("Supply a file path")?;
    let mut file = File::open(path).map_err(|e| format!("Open failed with {e}"))?;
    let len = file.metadata().map_err(|e| format!("Length unavailable ({e})"))?.len();
    // Separate budgets for inspection and frame access.
    let limits = Limits {
        extent: 1 << 30,
        inspected: 64 << 10,
        skipped: 1 << 30,
        chunks: 1024,
        metadata_bytes: 16 << 20,
        descriptors: 1024,
        requests: 4096,
        channels: 8,
        frames: 200_000_000,
        block_bytes: 64,
        scratch: 64,
        work: 80 << 10,
    };
    let mut buf = [0; 64];
    let mut inspector = Inspector::new(SizeMode::Strict, limits, Some(len), None);
    while let Some(need) = inspector.need() {
        let n = fetch(&mut file, need, &mut buf)?;
        inspector.feed(need.offset, &buf[..n], n == 0).map_err(|e| format!("Inspection failed with {e:?}"))?;
    }
    let layout = inspector.layout().ok_or("Missing layout")?;
    println!("{layout:#?}");
    if layout.frames == 0 {
        return Ok(());
    }

    let mut scratch = [0; 64];
    let mut reader = Reader::new(layout, Padding::Reject, limits, &mut scratch).map_err(|e| format!("Cannot start decoder ({e:?})"))?;
    let mut samples = [Sample::Signed(0); 8];
    let frame = &mut samples[..usize::from(layout.channels)];
    while let Some(need) = reader.progress().need {
        let n = fetch(&mut file, need, &mut buf)?;
        let progress = reader.read(need.offset, &buf[..n], n == 0, frame).map_err(|e| format!("Frame read failed with {e:?}"))?;
        if progress.produced == 1 {
            println!("First frame {frame:?}");
            return Ok(());
        }
    }
    Err("No complete frame".into())
}
