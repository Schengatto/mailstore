use mailstore_parse::safe_file_name;

const FALLBACK: &str = "unnamed";

fn assert_table(cases: &[(&str, &str)]) {
    for (input, expected) in cases {
        assert_eq!(safe_file_name(input), *expected, "input {input:?}");
    }
}

#[test]
fn ordinary_names_are_unchanged() {
    assert_table(&[
        ("report.pdf", "report.pdf"),
        ("Invoice no. 12 (copy).docx", "Invoice no. 12 (copy).docx"),
        ("caffè-日本語.txt", "caffè-日本語.txt"),
        (".gitignore", ".gitignore"),
        ("archive.tar.gz", "archive.tar.gz"),
    ]);
}

#[test]
fn keeps_only_the_last_path_component() {
    assert_table(&[
        ("../../etc/passwd", "passwd"),
        ("..\\..\\Windows\\win.ini", "win.ini"),
        ("C:\\Users\\a\\secret.txt", "secret.txt"),
        ("/etc/shadow", "shadow"),
        ("dir/sub\\file.txt", "file.txt"),
    ]);
}

#[test]
fn dot_names_and_empty_input_use_the_fallback() {
    assert_table(&[
        ("", FALLBACK),
        (".", FALLBACK),
        ("..", FALLBACK),
        ("...", FALLBACK),
        ("dir/", FALLBACK),
        ("   ", FALLBACK),
        (". . .", FALLBACK),
    ]);
}

#[test]
fn replaces_characters_windows_forbids() {
    assert_table(&[
        ("a:b*c?d\"e<f>g|h.txt", "a_b_c_d_e_f_g_h.txt"),
        ("what?.txt", "what_.txt"),
    ]);
}

#[test]
fn replaces_control_and_bidirectional_characters() {
    assert_table(&[
        ("a\u{0}b\u{7}c\u{1F}.txt", "a_b_c_.txt"),
        ("a\u{7F}b\u{85}c.txt", "a_b_c.txt"),
        ("invoice\u{202E}fdp.exe", "invoice_fdp.exe"),
        ("x\u{2066}y\u{2069}z.txt", "x_y_z.txt"),
        ("line\r\nbreak.txt", "line__break.txt"),
    ]);
}

#[test]
fn prefixes_windows_reserved_device_names() {
    assert_table(&[
        ("CON", "_CON"),
        ("con.txt", "_con.txt"),
        ("NUL.tar.gz", "_NUL.tar.gz"),
        ("Prn.log", "_Prn.log"),
        ("aux", "_aux"),
        ("COM1", "_COM1"),
        ("com0.txt", "_com0.txt"),
        ("LPT9.dat", "_LPT9.dat"),
        ("CON .txt", "_CON .txt"),
    ]);
}

#[test]
fn leaves_names_that_only_resemble_reserved_devices() {
    assert_table(&[
        ("CONSOLE.txt", "CONSOLE.txt"),
        ("COM10.txt", "COM10.txt"),
        ("COM.txt", "COM.txt"),
        ("LPT.txt", "LPT.txt"),
        ("xCON.txt", "xCON.txt"),
        ("NULL", "NULL"),
    ]);
}

#[test]
fn strips_trailing_dots_and_spaces() {
    assert_table(&[
        ("report.pdf.", "report.pdf"),
        ("report.pdf   ", "report.pdf"),
        ("report. . .", "report"),
        ("name.", "name"),
    ]);
}

#[test]
fn caps_the_length_at_255_bytes_and_keeps_the_extension() {
    let long_ascii = format!("{}.pdf", "a".repeat(400));
    let shortened = safe_file_name(&long_ascii);
    assert_eq!(shortened.len(), 255);
    assert!(shortened.ends_with(".pdf"));

    let exact = "b".repeat(255);
    assert_eq!(safe_file_name(&exact), exact);
}

#[test]
fn cuts_on_a_character_boundary() {
    let multibyte = format!("{}.txt", "è".repeat(200));
    let shortened = safe_file_name(&multibyte);
    assert!(shortened.len() <= 255);
    assert!(shortened.ends_with(".txt"));
    assert!(shortened.starts_with('è'));
    assert!(shortened.trim_end_matches(".txt").chars().all(|c| c == 'è'));
}

#[test]
fn a_huge_extension_does_not_survive_the_cut() {
    let name = format!("a.{}", "x".repeat(400));
    let shortened = safe_file_name(&name);
    assert_eq!(shortened.len(), 255);
}

#[test]
fn cut_names_end_without_dots_or_spaces() {
    let name = format!("{} ", "a".repeat(254));
    assert_eq!(safe_file_name(&name), "a".repeat(254));
    let dotted = format!("{}.{}", "a".repeat(254), "b".repeat(400));
    assert!(!safe_file_name(&dotted).ends_with(['.', ' ']));
}

#[test]
fn sanitising_twice_gives_the_same_name() {
    let long_name = format!("{}.pdf", "ü".repeat(300));
    let samples = [
        "report.pdf",
        "../../etc/passwd",
        "CON",
        "con.txt",
        "a:b*c.txt",
        "invoice\u{202E}fdp.exe",
        "name.  ",
        "",
        "..",
        "COM1.",
        "x. .",
        long_name.as_str(),
    ];
    for sample in samples {
        let once = safe_file_name(sample);
        assert_eq!(safe_file_name(&once), once, "sample {sample:?}");
    }
}
