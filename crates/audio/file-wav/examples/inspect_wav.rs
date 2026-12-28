use std::env;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::process::ExitCode;

use transit_audio_file_wav::{Descriptor, Dimension, Entry, Finding, Inspector, Limits, Need, Report, Revision, Status, Window};

const DESCRIPTOR_CAPACITY: usize = 128;
const TABLE_CAPACITY: usize = 64;
const FINDING_CAPACITY: usize = 32;

fn inspection_limits() -> Limits {
    Limits::UNLIMITED
        .with(Dimension::Extent, 1_u64 << 36)
        .with(Dimension::Examined, 64 * 1024)
        .with(Dimension::Bypassed, 1_u64 << 36)
        .with(Dimension::Chunks, 128)
        .with(Dimension::Entries, 64)
        .with(Dimension::Descriptors, 128)
        .with(Dimension::Metadata, 64 * 1024 * 1024)
        .with(Dimension::Windows, 4096)
        .with(Dimension::Scratch, 16)
        .with(Dimension::Findings, 1024)
        .with(Dimension::Work, (1_u64 << 36) + 1_000_000)
}

fn print_report(report: &Report, findings: &[Finding]) {
    println!("Inspection status: {:?}", report.status);

    if let Some(family) = report.family {
        println!("Family: {:?}", family.value);
    }

    if let Some(form) = report.form {
        println!("Form bytes: [{}..{})", form.start, form.end);
    }

    if let Some(layout) = report.layout {
        println!("Representation: {:?}", layout.representation);
        println!("Channels: {}", layout.channels);
        println!("Rate: {} Hz", layout.rate);
        println!("Stored bytes per channel sample: {}", layout.stored_bytes);
        println!("Valid bits: {}", layout.valid_bits);
        println!("Frame stride: {} bytes", layout.stride);
    }

    if let Some(audio) = report.audio {
        println!("Declared audio bytes: [{}..{})", audio.start, audio.end);
    }

    if let Some(audio) = report.proved_audio {
        println!("Proved audio bytes: [{}..{})", audio.start, audio.end);
    }

    if let Some(frames) = report.declared_frames {
        println!("Declared frames: {} complete, {} remaining bytes", frames.complete, frames.remainder);
    }

    if let Some(frames) = report.proved_frames {
        println!("Proved frames: {} complete, {} remaining bytes", frames.complete, frames.remainder);
    }

    println!("Chunk descriptors: {}", report.descriptors);
    println!("Extended table entries: {}", report.entries);
    println!("Examined bytes: {}", report.usage.get(Dimension::Examined));
    println!("Bypassed bytes: {}", report.usage.get(Dimension::Bypassed));
    println!("Submitted windows: {}", report.usage.get(Dimension::Windows));
    println!("Work units: {}", report.usage.get(Dimension::Work));
    println!("Findings: {} total, {} retained, {} omitted", report.total, report.retained, report.omitted);

    for finding in findings {
        println!(
            "  Byte {}: {:?}, identifier {:?}, occurrence {:?}, observed {:?}, required {:?}",
            finding.at, finding.reason, finding.id, finding.occurrence, finding.observed, finding.required
        );
    }

    if report.clean() {
        println!("Inspection completed cleanly within the G1 profile.");
    } else {
        println!("Direct frame access is unavailable.");
        println!("Stop offset: {}", report.stop);
        println!("Remaining scope: {:?}", report.scope);
    }
}

fn inspect_file(path: &Path) -> io::Result<bool> {
    let mut file = File::open(path)?;
    let metadata = file.metadata()?;

    if !metadata.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "expected a regular seekable file"));
    }

    // The caller binds this identity to one unchanged open file.
    let revision = Revision(1);
    let end = metadata.len();

    let mut descriptors = [Descriptor::EMPTY; DESCRIPTOR_CAPACITY];
    let mut entries = [Entry::EMPTY; TABLE_CAPACITY];
    let mut findings = [Finding::EMPTY; FINDING_CAPACITY];
    let mut buffer = [0_u8; 16];

    let mut inspector = Inspector::new(revision, 0, Some(end), inspection_limits(), &mut descriptors, &mut entries, &mut findings)
        .map_err(|error| io::Error::other(format!("inspection setup failed: {error:?}")))?;

    // The confirmed file length establishes contiguous presence.
    // Seek directly to each requested structural field. The inspector
    // bypasses audio and opaque payloads without reading their bytes.
    loop {
        let status = inspector.report().status;

        let span = match status {
            Status::Complete | Status::Stopped(_) => break,
            Status::Need(Need::Bytes(span)) => span,
            Status::Need(Need::Presence(span)) => {
                return Err(io::Error::other(format!("unexpected presence request for confirmed storage: {span:?}")));
            }
            Status::Need(Need::End(offset)) => {
                return Err(io::Error::other(format!("unexpected end request at byte {offset}")));
            }
        };

        let length = span
            .len()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|&n| n != 0 && n <= buffer.len())
            .ok_or_else(|| io::Error::other(format!("invalid structural field request: {span:?}")))?;

        let read_result = file.seek(SeekFrom::Start(span.start)).and_then(|_| file.read_exact(&mut buffer[..length]));

        if let Err(error) = read_result {
            inspector.io_failure(revision).map_err(|failure| io::Error::other(format!("cannot record source failure: {failure:?}")))?;

            print_report(&inspector.report(), inspector.findings());

            return Err(io::Error::new(error.kind(), format!("cannot read structural field at byte {}: {error}", span.start)));
        }

        inspector
            .submit(Window { revision, at: span.start, bytes: &buffer[..length] })
            .map_err(|error| io::Error::other(format!("input rejected at byte {}: {error:?}", span.start)))?;
    }

    let report = inspector.report();
    print_report(&report, inspector.findings());
    Ok(report.clean())
}

fn usage(program: &OsStr) {
    println!("Usage: {} <wave-file>", program.to_string_lossy());
    println!("Inspect RIFF, RF64 or BW64 structure using bounded storage.");
    println!("Audio payloads are skipped. No sample decoding is performed.");
    println!("Supply a regular file that remains unchanged during inspection.");
}

fn main() -> ExitCode {
    let mut arguments = env::args_os();
    let program = arguments.next().unwrap_or_default();

    let Some(path) = arguments.next() else {
        usage(&program);
        return ExitCode::SUCCESS;
    };

    if path == OsStr::new("--help") || path == OsStr::new("-h") {
        usage(&program);
        return ExitCode::SUCCESS;
    }

    if arguments.next().is_some() {
        eprintln!("Expected exactly one input file.");
        usage(&program);
        return ExitCode::FAILURE;
    }

    match inspect_file(Path::new(&path)) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("{}: {error}", path.to_string_lossy());
            ExitCode::FAILURE
        }
    }
}
