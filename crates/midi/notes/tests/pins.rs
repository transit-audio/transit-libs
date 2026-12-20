use transit_midi_notes::{MiddleC::*, note_name, octave, parse_note, parse_note_or_number};

#[test]
fn every_number_in_both_conventions() {
    let spellings = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    for (middle, mut oct) in [(C3, -2), (C4, -1)] {
        let mut names = spellings.iter().cycle();
        for n in 0..=127 {
            let name = format!("{}{oct}", names.next().unwrap());
            assert_eq!(note_name(n, middle).unwrap().to_string(), name);
            assert_eq!(octave(n, middle), Some(oct));
            assert_eq!(parse_note(&name, middle, None), Some(n));
            if name.starts_with('B') {
                oct += 1;
            }
        }
        for n in 128..=255 {
            assert_eq!(note_name(n, middle), None);
            assert_eq!(octave(n, middle), None);
        }
        for n in 0..=255 {
            let text = format!(" 00{n} ");
            assert_eq!(parse_note(&text, middle, Some(3)), None);
            assert_eq!(parse_note_or_number(&text, middle, None), (n < 128).then_some(n));
        }
    }
}

#[test]
fn accidentals_move_across_octaves_before_range_check() {
    for (s, n) in [
        ("B#-2", 0),
        ("c-1", 0),
        ("d♭-1", 1),
        ("Cb4", 59),
        ("B♯3", 60),
        ("  c0004\t", 60),
        ("e#4", 65),
        ("Fb4", 64),
        ("bb4", 70),
        ("b4", 71),
        ("G9", 127),
        ("g♭9", 126),
    ] {
        assert_eq!(parse_note(s, C4, None), Some(n), "{s}");
        assert_eq!(parse_note_or_number(s, C4, Some(i32::MAX)), Some(n));
    }
    assert_eq!(parse_note("B#", C3, Some(2)), Some(60));
    assert_eq!(parse_note("B#", C3, None), None);
    assert_eq!(parse_note("Cb", C4, Some(i32::MIN)), None);
    assert_eq!(parse_note("B#", C4, Some(i32::MAX)), None);
}

#[test]
fn invalid_fields_do_not_fall_back() {
    for text in [
        "",
        " ",
        "A+1",
        "C--1",
        "B-",
        "Cb-1",
        "G#9",
        "a♭9",
        "C10",
        "C-2",
        "C 4",
        "BB4",
        "C##3",
        "Dbb4",
        "F♯♯3",
        "NaN",
        "♭D",
        "C４",
        "+60",
        "-1",
        "60f",
        "C999999999999999999999999",
        "99999999999",
        "C3..4",
        "🦀4",
    ] {
        assert_eq!(parse_note_or_number(text, C4, Some(4)), None, "{text}");
    }
}
