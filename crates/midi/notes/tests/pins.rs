use transit_midi_notes::{
    MiddleC::*,
    Naming::{self, *},
    Spelling::*,
    note_name, octave, parse_note, parse_note_in, parse_note_or_number, parse_note_or_number_in,
};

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

#[test]
fn every_number_in_every_naming_and_spelling() {
    let tables = [
        (English, Sharps, ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"]),
        (English, Flats, ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"]),
        (FixedDo, Sharps, ["Do", "Do#", "Re", "Re#", "Mi", "Fa", "Fa#", "Sol", "Sol#", "La", "La#", "Si"]),
        (FixedDo, Flats, ["Do", "Reb", "Re", "Mib", "Mi", "Fa", "Solb", "Sol", "Lab", "La", "Sib", "Si"]),
        (German, Sharps, ["C", "Cis", "D", "Dis", "E", "F", "Fis", "G", "Gis", "A", "Ais", "H"]),
        (German, Flats, ["C", "Des", "D", "Es", "E", "F", "Ges", "G", "As", "A", "B", "H"]),
    ];
    for (naming, spelling, names) in tables {
        for (middle, lowest) in [(C3, -2), (C4, -1)] {
            for n in 0..=127u8 {
                let oct = lowest + i32::from(n / 12);
                let name = format!("{}{oct}", names[usize::from(n % 12)]);
                let shown = note_name(n, middle).unwrap().with(naming, spelling);
                assert_eq!(shown.to_string(), name);
                let mut texts = vec![name.clone(), name.to_lowercase(), format!(" {name}\t")];
                // Only German has no case-sensitive flat sign.
                if naming == German || spelling == Sharps {
                    texts.push(name.to_uppercase());
                }
                for text in texts {
                    assert_eq!(parse_note_in(&text, naming, middle, None), Some(n), "{text}");
                    assert_eq!(parse_note_or_number_in(&text, naming, middle, None), Some(n), "{text}");
                }
                let bare = names[usize::from(n % 12)];
                assert_eq!(parse_note_in(bare, naming, middle, Some(oct)), Some(n), "{bare}");
                assert_eq!(parse_note_in(bare, naming, middle, None), None, "{bare}");
            }
        }
    }
    for n in 0..=127u8 {
        let default = note_name(n, C4).unwrap();
        assert_eq!(default.with(English, Sharps), default);
        assert_eq!(default.with(German, Flats).with(English, Sharps), default);
        for naming in [English, FixedDo, German] {
            let text = format!(" 0{n} ");
            assert_eq!(parse_note_or_number_in(&text, naming, C4, None), Some(n));
            assert_eq!(parse_note_in(&text, naming, C4, Some(3)), None);
            assert_eq!(parse_note_in(&default.to_string(), English, C4, None), parse_note(&default.to_string(), C4, None));
        }
    }
}

#[test]
fn each_naming_reads_only_its_own_names() {
    let cases: [(Naming, &[(&str, u8)]); 3] = [
        (English, &[("B4", 71), ("Bb4", 70), ("E4", 64), ("A4", 69)]),
        (
            FixedDo,
            &[
                ("Do4", 60),
                ("do♯4", 61),
                ("RE4", 62),
                ("Ré4", 62),
                ("ré♭4", 61),
                ("RÉ4", 62),
                ("Mib4", 63),
                ("mi#4", 65),
                ("Fab4", 64),
                ("SOL4", 67),
                ("Sol♭4", 66),
                ("la-1", 9),
                ("Si#3", 60),
                ("Dob4", 59),
                ("si♭4", 70),
            ],
        ),
        (
            German,
            &[
                ("B4", 70),
                ("b4", 70),
                ("H4", 71),
                ("h4", 71),
                ("His3", 60),
                ("Ces4", 59),
                ("CIS4", 61),
                ("des4", 61),
                ("Es4", 63),
                ("ES4", 63),
                ("Eis4", 65),
                ("Fes4", 64),
                ("as4", 68),
                ("Ais4", 70),
                ("Ges-1", 6),
                ("E4", 64),
                ("A4", 69),
            ],
        ),
    ];
    for (naming, accepted) in cases {
        for &(text, n) in accepted {
            assert_eq!(parse_note_in(text, naming, C4, None), Some(n), "{text}");
        }
    }
    let rejected: [(Naming, &[&str]); 3] = [
        (English, &["Do4", "Sol4", "H4", "Cis4", "Es4", "As4", "Des4"]),
        (
            FixedDo,
            &["C4", "B4", "H4", "Ti4", "Ut4", "So4", "D4", "Dó4", "Re\u{301}4", "Rè4", "Soll4", "Do##4", "Dobb4", "DoB4", "Dois4", "Sol 4", "ｄｏ4"],
        ),
        (
            German,
            &[
                "C#4", "C♯4", "Db4", "D♭4", "Bb4", "Hes4", "Bes4", "Bis4", "Ees4", "Aes4", "Eses4", "Ases4", "Cisis4", "Deses4", "Cs4", "Ds4", "Hs4",
                "Do4", "is4", "C is4", "Cıs4",
            ],
        ),
    ];
    for (naming, texts) in rejected {
        for &text in texts {
            assert_eq!(parse_note_or_number_in(text, naming, C4, Some(4)), None, "{text}");
        }
    }
    for naming in [English, FixedDo, German] {
        for text in ["", " ", "4", "-1", "#4", "b", "s4", "X4"] {
            assert_eq!(parse_note_in(text, naming, C4, None), None, "{text}");
        }
    }
    // The low and high ends move with the accidental in every system.
    assert_eq!(parse_note_in("Dob-1", FixedDo, C4, None), None);
    assert_eq!(parse_note_in("Ces-1", German, C4, None), None);
    assert_eq!(parse_note_in("Si#-2", FixedDo, C4, None), Some(0));
    assert_eq!(parse_note_in("His-2", German, C4, None), Some(0));
    assert_eq!(parse_note_in("Sol9", FixedDo, C4, None), Some(127));
    assert_eq!(parse_note_in("Sol#9", FixedDo, C4, None), None);
    assert_eq!(parse_note_in("Gis9", German, C4, None), None);
    assert_eq!(parse_note_in("His", German, C4, Some(i32::MAX)), None);
    assert_eq!(parse_note_in("Dob", FixedDo, C4, Some(i32::MIN)), None);
}
