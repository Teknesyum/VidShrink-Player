use std::collections::BTreeSet;

use vidshrink_cli::completion::{Command, Shell, commands, parse, script};

const LANGUAGE: [&str; 2] = ["--dil", "--lang"];
const HELP: [&str; 3] = ["-h", "--yardim", "--help"];

fn ask(command: &Command, words: &[&str]) -> Result<(), String> {
    let base: &[&str] = match command.names[0] {
        "kucult" => &["kucult", "a.mp4", "--hedef", "10"],
        "izle" => &["klasor", "--hedef", "10", "--cikti", "c"],
        "donustur" => &["a.mp4"],
        "teslim" => &["a.vsproj"],
        "denetim" => &["durum"],
        _ => &[],
    };
    let args: Vec<String> = base.iter().chain(words).map(|w| w.to_string()).collect();
    match command.names[0] {
        "kucult" => vidshrink_cli::parse(&args).map(drop),
        "izle" => vidshrink_cli::watch::parse(&args).map(drop),
        "donustur" => vidshrink_cli::convert::parse(&args).map(drop),
        "teslim" => vidshrink_cli::edit::parse(&args).map(drop),
        "denetim" => vidshrink_cli::remote::parse(&args).map(drop),
        "kaydet" => vidshrink_cli::record::parse(&args).map(drop),
        "profiller" => vidshrink_cli::profiles::parse(&args).map(drop),
        other => panic!("{other} seçenek almamalı"),
    }
}

#[test]
fn her_secenek_ayristiricida_var() {
    for command in commands() {
        for option in command
            .value_options
            .iter()
            .filter(|o| !LANGUAGE.contains(*o))
        {
            let error = ask(&command, &[option]).unwrap_err();
            assert!(
                error.contains("bir değer bekliyor"),
                "{} {option}: {error}",
                command.names[0]
            );
        }
        for option in command.flags.iter().filter(|o| !HELP.contains(*o)) {
            if let Err(error) = ask(&command, &[option]) {
                assert!(
                    !error.contains("bilinmeyen seçenek")
                        && !error.contains("almaz")
                        && !error.contains("bir değer bekliyor"),
                    "{} {option}: {error}",
                    command.names[0]
                );
            }
        }
    }
}

#[test]
fn ayristiricidaki_her_secenek_tabloda() {
    let known: BTreeSet<&str> = commands().iter().flat_map(Command::options).collect();
    let sources = [
        include_str!("../src/lib.rs"),
        include_str!("../src/convert.rs"),
        include_str!("../src/edit.rs"),
        include_str!("../src/external.rs"),
        include_str!("../src/profiles.rs"),
        include_str!("../src/record.rs"),
        include_str!("../src/remote.rs"),
        include_str!("../src/source_titles.rs"),
        include_str!("../src/tuning.rs"),
        include_str!("../src/watch.rs"),
    ];
    let mut seen = 0;
    for word in sources.iter().flat_map(|s| s.split('"')) {
        let name = word.strip_prefix("--").unwrap_or_default();
        if !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
            seen += 1;
            assert!(known.contains(word), "{word} tamamlamada yok");
        }
    }
    assert!(seen > 100, "kaynaktan yalnız {seen} seçenek okundu");
}

#[test]
fn onerilen_degerler_kabul_ediliyor() {
    for command in commands() {
        for (options, values) in &command.values {
            for option in *options {
                assert!(command.value_options.contains(option), "{option}");
                if LANGUAGE.contains(option) {
                    continue;
                }
                for value in values {
                    if let Err(error) = ask(&command, &[option, value]) {
                        let needs_rectangle = ["elle", "custom"].contains(value);
                        assert!(
                            needs_rectangle || command.names[0] == "donustur",
                            "{option} {value}: {error}"
                        );
                        assert!(!error.contains("bilinmeyen"), "{option} {value}: {error}");
                    }
                }
            }
        }
    }
}

#[test]
fn kabuk_adi_okunuyor() {
    let shell = |name: &str| parse(&[name.to_owned()]);
    assert_eq!(shell("bash"), Ok(Shell::Bash));
    assert_eq!(shell("ZSH"), Ok(Shell::Zsh));
    assert_eq!(shell("fish"), Ok(Shell::Fish));
    assert_eq!(shell("pwsh"), Ok(Shell::PowerShell));
    assert!(shell("cmd").unwrap_err().contains("bilinmeyen kabuk"));
    assert!(parse(&[]).unwrap_err().contains("bir kabuk ister"));
    assert!(parse(&["bash".into(), "zsh".into()]).is_err());
}

#[test]
fn betikler_komutlari_tasiyor() {
    for shell in [Shell::Bash, Shell::Zsh, Shell::Fish, Shell::PowerShell] {
        let text = script(shell);
        for command in commands() {
            for name in command.names {
                assert!(text.contains(name), "{shell:?}: {name}");
            }
        }
        assert!(text.contains("discord-free"), "{shell:?}");
        assert!(text.is_ascii(), "{shell:?}");
    }
}
