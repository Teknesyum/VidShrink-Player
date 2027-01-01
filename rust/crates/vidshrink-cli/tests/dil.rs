use std::collections::BTreeSet;
use std::process::{Command, Output};

use vidshrink_cli::completion::commands;
use vidshrink_cli::text::{Language, split_language};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vidshrink"))
        .args(args)
        .output()
        .unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

fn stdout(args: &[&str]) -> String {
    String::from_utf8(run(args).stdout).unwrap()
}

fn split(args: &[&str]) -> (Vec<String>, Option<Language>, Option<String>) {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let selection = split_language(&args);
    (selection.rest, selection.language, selection.invalid)
}

fn turkish(text: &str) -> bool {
    text.contains(|c| "çğıöşüÇĞİÖŞÜ".contains(c))
}

#[test]
fn dil_bayragi_her_yazimiyla_okunur() {
    for value in ["tr", "TR", "tr-TR", "tr_TR", " tr "] {
        assert_eq!(
            split(&["--dil", value, "plan"]),
            (vec!["plan".into()], Some(Language::Turkish), None),
            "{value}"
        );
    }
    assert_eq!(
        split(&["plan", "--lang=en", "a.mp4"]),
        (
            vec!["plan".into(), "a.mp4".into()],
            Some(Language::English),
            None
        )
    );
    assert_eq!(split(&["--dil", "de"]).2.as_deref(), Some("de"));
    assert_eq!(split(&["plan", "--lang"]).2.as_deref(), Some("--lang"));
    assert_eq!(split(&["--dil="]).2.as_deref(), Some(""));
    assert_eq!(split(&["--dilim", "a=b"]).0, ["--dilim", "a=b"]);
}

#[test]
fn sistem_dili_turkce_degilse_ingilizce_secilir() {
    assert_eq!(Language::for_system(Some("tr-TR")), Language::Turkish);
    assert_eq!(Language::for_system(Some("tr_TR.UTF-8")), Language::Turkish);
    for other in [Some("de-DE"), Some("en-US"), Some("C"), Some(""), None] {
        assert_eq!(Language::for_system(other), Language::English, "{other:?}");
    }
}

#[test]
fn yardim_secilen_dilde_yazilir() {
    let english = stdout(&["--help", "--lang", "en"]);
    assert!(english.starts_with("Usage:"), "{english}");
    assert!(!turkish(&english));
    assert!(stdout(&["--dil", "tr", "--yardim"]).starts_with("Kullanım:"));
}

#[test]
fn iki_yardim_ayni_secenekleri_sayar_ve_hepsi_vardir() {
    let known: BTreeSet<&str> = commands()
        .iter()
        .flat_map(|c| c.options())
        .chain([
            "--gunluk",
            "--log",
            "--surum",
            "--version",
            "--denetim-kanali",
            "--control-channel",
        ])
        .collect();
    for language in ["tr", "en"] {
        let text = stdout(&["--help", "--dil", language]);
        let options: Vec<&str> = text
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
            .filter(|w| w.starts_with("--"))
            .collect();
        assert!(options.len() > 100, "{language}: {}", options.len());
        for option in options {
            assert!(known.contains(option), "{language}: {option}");
        }
    }
}

#[test]
fn hata_secilen_dilde_yazilir() {
    let english = run(&["--lang", "en", "plan", "a.mp4", "--target", "x"]);
    assert_eq!(english.status.code(), Some(64));
    assert!(stderr(&english).starts_with("invalid size: x\n"));
    let turkish = run(&["--dil", "tr", "plan", "a.mp4", "--target", "x"]);
    assert!(stderr(&turkish).starts_with("geçersiz boyut: x\n"));
}

#[test]
fn bilinmeyen_dil_yutulmaz() {
    let output = run(&["--dil", "de", "profiller"]);
    assert_eq!(output.status.code(), Some(64));
    assert!(output.stdout.is_empty());
    assert!(stderr(&output).contains("de"));
}

#[test]
fn profil_listesi_ingilizcede_turkce_tasimaz() {
    let text = stdout(&["presets", "--lang", "en"]);
    assert!(text.contains("Half size"), "{text}");
    assert!(!turkish(&text), "{text}");
}

#[test]
fn kaynakta_cevirisiz_metin_yok() {
    const WORDS: [&str; 7] = [
        "Kaynak",
        "Tahmin",
        "Komut",
        "Genel",
        "bitti",
        "kaydedici",
        "hata:",
    ];
    let mut seen = 0;
    for entry in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap() {
        let path = entry.unwrap().path();
        let source = std::fs::read_to_string(&path).unwrap();
        for (start, text) in literals(&source) {
            if !turkish(text) && !WORDS.iter().any(|w| text.contains(w)) {
                continue;
            }
            seen += 1;
            let before = source[..start].trim_end();
            assert!(
                ["say!(", "pick(", "const USAGE_TR: &str ="]
                    .iter()
                    .any(|call| before.ends_with(call)),
                "{}: {text}",
                path.display()
            );
        }
    }
    assert!(seen > 150, "yalnız {seen} metin okundu");
}

fn literals(source: &str) -> Vec<(usize, &str)> {
    let bytes = source.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at..].starts_with(b"'\"'") {
            at += 3;
            continue;
        }
        if bytes[at] != b'"' {
            at += 1;
            continue;
        }
        let start = at;
        at += 1;
        while bytes[at] != b'"' {
            at += if bytes[at] == b'\\' { 2 } else { 1 };
        }
        found.push((start, &source[start + 1..at]));
        at += 1;
    }
    found
}
