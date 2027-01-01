use crate::text::pick;
use vidshrink_core::engine::presets;

use crate::convert::{AUDIO_CODECS, CONTAINERS, VIDEO_CODECS};
use crate::edit::MODES;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    Bash,
    Zsh,
    Fish,
    PowerShell,
}

const SHELLS: [&str; 4] = ["bash", "zsh", "fish", "powershell"];

pub fn parse(args: &[String]) -> Result<Shell, String> {
    match args {
        [] => Err(pick(
            "tamamlama bir kabuk ister: bash, zsh, fish ya da powershell",
            "completion needs a shell: bash, zsh, fish or powershell",
        )
        .into()),
        [name] => Ok(match name.trim().to_ascii_lowercase().as_str() {
            "bash" => Shell::Bash,
            "zsh" => Shell::Zsh,
            "fish" => Shell::Fish,
            "powershell" | "pwsh" | "ps" => Shell::PowerShell,
            _ => {
                return Err(say!(
                    "bilinmeyen kabuk: {name}; bash, zsh, fish ya da powershell verin",
                    "unknown shell: {name}; use bash, zsh, fish or powershell"
                ));
            }
        }),
        [_, extra, ..] => Err(say!("fazladan değer: {extra}", "unexpected value: {extra}")),
    }
}

type Words = &'static [&'static str];

pub struct Command {
    pub names: Words,
    pub flags: Vec<&'static str>,
    pub value_options: Vec<&'static str>,
    pub values: Vec<(Words, Vec<&'static str>)>,
    pub positional: Words,
}

impl Command {
    pub fn options(&self) -> Vec<&'static str> {
        [self.flags.as_slice(), self.value_options.as_slice()].concat()
    }

    fn values_of(&self, option: &str) -> Option<&[&'static str]> {
        self.values
            .iter()
            .find(|(options, _)| options.contains(&option))
            .map(|(_, values)| values.as_slice())
    }
}

const HELP: Words = &["-h", "--yardim", "--help"];

const LANGUAGE: Words = &["--dil", "--lang"];

const SIZE_FLAGS: Words = &[
    "--json",
    "--vmaf",
    "--olcumsuz",
    "--no-measure",
    "--hizli",
    "--fast",
];

const SIZE_VALUES: Words = &[
    "--hedef",
    "--target",
    "--kalite",
    "--quality",
    "--kodek",
    "--codec",
    "--cikti",
    "--output",
    "-o",
    "--profil",
    "--profile",
    "--profil-dosyasi",
    "--preset-file",
    "--oncelik",
    "--priority",
    "--is-parcacigi",
    "--threads",
];

const SINGLE_FLAGS: Words = &[
    "--kirp",
    "--crop",
    "--tarama",
    "--scan",
    "--ana-icerik",
    "--main-feature",
    "--ses-temizle",
    "--denoise",
    "--ses-normal",
    "--loudnorm",
    "--yan-altyazi",
    "--sidecar-subtitles",
    "--ses-degistir",
    "--replace-audio",
    "--yak-kutu",
    "--burn-box",
    "--altyazi-tara",
    "--subtitle-scan",
    "--meta-yok",
    "--no-metadata",
    "--ilk-altyazi",
    "--first-subtitle",
    "--sabit-kare",
    "--cfr",
    "--tavan-kare",
    "--pfr",
];

const SINGLE_VALUES: Words = &[
    "--crf",
    "--on-ayar",
    "--preset",
    "--modul",
    "--modulus",
    "--kes",
    "--cut",
    "--bolum",
    "--chapters",
    "--kirpma-kipi",
    "--crop-mode",
    "--baslik",
    "--title",
    "--asgari-sure",
    "--min-duration",
    "--azami-sure",
    "--max-duration",
    "--suzgec",
    "--filters",
    "--ses-kodek",
    "--audio-codec",
    "--ses-kazanc",
    "--gain",
    "--ses-hizi",
    "--arate",
    "--ses-drc",
    "--drc",
    "--altyazi",
    "--subtitle",
    "--ses-dosyasi",
    "--audio-file",
    "--yak",
    "--burn",
    "--yak-srt",
    "--srt-burn",
    "--yak-ass",
    "--ssa-burn",
    "--yak-yazi-tipi",
    "--burn-font",
    "--yak-boyut",
    "--burn-size",
    "--altyazi-dil",
    "--subtitle-lang",
    "--kare-hizi",
    "--fps",
];

const CONVERT_FLAGS: Words = &[
    "--meta-yok",
    "--no-metadata",
    "--onar",
    "--repair",
    "--bolumsuz",
    "--no-chapters",
    "--json",
];

const CONVERT_VALUES: Words = &[
    "--kap",
    "--container",
    "--kodek",
    "--codec",
    "--crf",
    "--bit-hizi",
    "--bitrate",
    "--cozunurluk",
    "--resolution",
    "--kare-hizi",
    "--fps",
    "--ses-kodek",
    "--audio-codec",
    "--ses-bit-hizi",
    "--audio-bitrate",
    "--kes",
    "--cut",
    "--cikti",
    "--output",
    "-o",
    "--ek-arguman",
    "--extra-args",
    "--etiket-baslik",
    "--tag-title",
    "--etiket-sanatci",
    "--tag-artist",
    "--etiket-yil",
    "--tag-year",
    "--etiket-yorum",
    "--tag-comment",
    "--kapak",
    "--cover",
    "--bolum-ekle",
    "--add-chapter",
];

pub fn commands() -> Vec<Command> {
    let size_values = || -> Vec<(Words, Vec<&'static str>)> {
        vec![
            (
                &["--kodek", "--codec"],
                vec!["auto", "otomatik", "h264", "hevc", "av1", "vp9"],
            ),
            (
                &["--oncelik", "--priority"],
                vec!["normal", "normalin-alti", "dusuk", "below-normal", "low"],
            ),
            (
                &["--profil", "--profile"],
                presets::built_in().iter().map(|p| p.id.as_str()).collect(),
            ),
        ]
    };
    let mut shrink_values = size_values();
    shrink_values.push((
        &["--ses-kodek", "--audio-codec"],
        vec!["aac", "ac3", "eac3", "flac"],
    ));
    shrink_values.push((
        &["--kirpma-kipi", "--crop-mode"],
        vec![
            "otomatik",
            "temkinli",
            "yok",
            "elle",
            "auto",
            "conservative",
            "none",
            "custom",
        ],
    ));
    let plain = |names: Words, positional: Words| Command {
        names,
        flags: Vec::new(),
        value_options: Vec::new(),
        values: Vec::new(),
        positional,
    };
    let mut commands = vec![
        Command {
            names: &["kucult", "shrink", "plan"],
            flags: [HELP, SIZE_FLAGS, SINGLE_FLAGS].concat(),
            value_options: [SIZE_VALUES, SINGLE_VALUES].concat(),
            values: shrink_values,
            positional: &[],
        },
        Command {
            names: &["izle", "watch"],
            flags: [HELP, SIZE_FLAGS, &["--bir-kez", "--once"]].concat(),
            value_options: [SIZE_VALUES, &["--aralik", "--interval"]].concat(),
            values: size_values(),
            positional: &[],
        },
        Command {
            names: &["donustur", "convert"],
            flags: [HELP, CONVERT_FLAGS].concat(),
            value_options: CONVERT_VALUES.to_vec(),
            values: vec![
                (&["--kap", "--container"], CONTAINERS.to_vec()),
                (&["--kodek", "--codec"], VIDEO_CODECS.to_vec()),
                (
                    &["--ses-kodek", "--audio-codec"],
                    [&["yok"], AUDIO_CODECS.as_slice()].concat(),
                ),
                (
                    &["--cozunurluk", "--resolution"],
                    vec![
                        "kaynak", "source", "2160", "1440", "1080", "720", "480", "360",
                    ],
                ),
                (
                    &["--kare-hizi", "--fps"],
                    vec!["kaynak", "source", "24", "25", "30", "50", "60"],
                ),
            ],
            positional: &[],
        },
        Command {
            names: &["teslim", "export"],
            flags: [HELP, &["--meta-yok", "--no-metadata", "--json"]].concat(),
            value_options: vec!["--kip", "--mode", "--cikti", "--output", "-o"],
            values: vec![(&["--kip", "--mode"], MODES.to_vec())],
            positional: &[],
        },
        Command {
            names: &["kaydet", "record"],
            flags: [HELP, &["--json"]].concat(),
            value_options: vec![
                "--sure",
                "--duration",
                "--cikti",
                "--output",
                "-o",
                "--ayarlar",
                "--settings",
            ],
            values: Vec::new(),
            positional: &[],
        },
        Command {
            names: &["denetim", "control"],
            flags: [HELP, &["--json"]].concat(),
            value_options: Vec::new(),
            values: Vec::new(),
            positional: &["kayit-baslat", "kayit-durdur", "durum"],
        },
        Command {
            names: &["profiller", "presets"],
            flags: HELP.to_vec(),
            value_options: vec!["--disa-aktar", "--export", "--profil", "--profile"],
            values: Vec::new(),
            positional: &[],
        },
        plain(&["tamamlama", "completion"], &SHELLS),
        plain(&["gunluk"], &[]),
        plain(&["yardim", "help"], &[]),
        plain(&["surum", "version"], &[]),
    ];
    for command in commands.iter_mut().filter(|c| !c.flags.is_empty()) {
        command.value_options.extend(LANGUAGE);
        command.values.push((LANGUAGE, vec!["tr", "en"]));
    }
    commands
}

pub fn script(shell: Shell) -> String {
    let commands = commands();
    match shell {
        Shell::Bash => format!(
            "# vidshrink bash tamamlama: source <(vidshrink tamamlama bash)\n{}",
            bash_body(&commands)
        ),
        Shell::Zsh => format!(
            "# vidshrink zsh tamamlama: source <(vidshrink tamamlama zsh)\n\
             (( $+functions[compdef] )) || {{ autoload -Uz compinit && compinit; }}\n\
             autoload -U +X bashcompinit && bashcompinit\n{}",
            bash_body(&commands)
        ),
        Shell::Fish => fish(&commands),
        Shell::PowerShell => powershell(&commands),
    }
}

fn names(commands: &[Command]) -> Vec<&'static str> {
    commands.iter().flat_map(|c| c.names).copied().collect()
}

fn bash_reply(indent: &str, words: &[&str]) -> String {
    format!(
        "{indent}COMPREPLY=( $(compgen -W \"{}\" -- \"$cur\") )\n{indent}return 0\n",
        words.join(" ")
    )
}

fn bash_body(commands: &[Command]) -> String {
    let mut text = String::from(
        r#"_vidshrink() {
    local cur prev cmd opts
    COMPREPLY=()
    cur="${COMP_WORDS[COMP_CWORD]}"
    prev="${COMP_WORDS[COMP_CWORD-1]}"
    if [[ $COMP_CWORD -eq 1 ]]; then
"#,
    );
    text += &bash_reply("        ", &names(commands));
    text += "    fi\n    cmd=\"${COMP_WORDS[1]}\"\n    opts=\"\"\n    case \"$cmd\" in\n";
    for command in commands {
        text += &format!("        {})\n", command.names.join("|"));
        if !command.positional.is_empty() {
            text += &bash_reply("            ", command.positional);
            text += "            ;;\n";
            continue;
        }
        if !command.values.is_empty() {
            text += "            case \"$prev\" in\n";
            for (options, values) in &command.values {
                text += &format!("                {})\n", options.join("|"));
                text += &bash_reply("                    ", values);
                text += "                    ;;\n";
            }
            text += "            esac\n";
        }
        text += &format!(
            "            opts=\"{}\"\n            ;;\n",
            command.options().join(" ")
        );
    }
    text += r#"    esac
    if [[ "$cur" == -* ]]; then
        COMPREPLY=( $(compgen -W "$opts" -- "$cur") )
        return 0
    fi
    COMPREPLY=( $(compgen -f -- "$cur") )
}
complete -o filenames -o bashdefault -F _vidshrink vidshrink vidshrink-cli
"#;
    text
}

fn fish(commands: &[Command]) -> String {
    let mut text = format!(
        "# vidshrink fish tamamlama: vidshrink tamamlama fish | source\n\
         complete -c vidshrink -n \"__fish_use_subcommand\" -f -a \"{}\"\n",
        names(commands).join(" ")
    );
    for command in commands {
        let head = format!(
            "complete -c vidshrink -n \"__fish_seen_subcommand_from {}\"",
            command.names.join(" ")
        );
        if !command.positional.is_empty() {
            text += &format!("{head} -f -a \"{}\"\n", command.positional.join(" "));
        }
        for option in command.options() {
            let name = match option.strip_prefix("--") {
                Some(long) => format!("-l {long}"),
                None => format!("-s {}", &option[1..]),
            };
            let tail = match command.values_of(option) {
                Some(values) => format!(" -x -a \"{}\"", values.join(" ")),
                None if command.value_options.contains(&option) => " -r".into(),
                None => String::new(),
            };
            text += &format!("{head} {name}{tail}\n");
        }
    }
    text + "complete -c vidshrink-cli -w vidshrink\n"
}

fn ps_list(words: &[&str]) -> String {
    let quoted: Vec<String> = words
        .iter()
        .map(|w| format!("'{}'", w.replace('\'', "''")))
        .collect();
    format!("@({})", quoted.join(", "))
}

fn powershell(commands: &[Command]) -> String {
    let mut options = String::new();
    let mut positional = String::new();
    let mut values = String::new();
    for command in commands {
        for name in command.names {
            options += &format!("        '{name}' = {}\n", ps_list(&command.options()));
            if !command.positional.is_empty() {
                positional += &format!("        '{name}' = {}\n", ps_list(command.positional));
            }
            for (keys, list) in &command.values {
                for key in *keys {
                    values += &format!("        '{name}|{key}' = {}\n", ps_list(list));
                }
            }
        }
    }
    let head = "# vidshrink PowerShell tamamlama: \
                vidshrink tamamlama powershell | Out-String | Invoke-Expression\n\
                Register-ArgumentCompleter -Native -CommandName \
                'vidshrink', 'vidshrink.exe', 'vidshrink-cli' -ScriptBlock {\n\
                \x20   param($wordToComplete, $commandAst, $cursorPosition)\n";
    let body = r#"    $elements = @($commandAst.CommandElements | Where-Object { $_.Extent.EndOffset -le $cursorPosition } | Select-Object -Skip 1 | ForEach-Object { $_.ToString() })
    if ($wordToComplete -ne '' -and $elements.Count -gt 0) { $elements = @($elements | Select-Object -SkipLast 1) }
    $candidates = @()
    if ($elements.Count -eq 0) { $candidates = $commands }
    else {
        $cmd = $elements[0]
        $key = $cmd + '|' + $elements[$elements.Count - 1]
        if ($values.ContainsKey($key)) { $candidates = $values[$key] }
        elseif ($elements.Count -eq 1 -and $positional.ContainsKey($cmd)) { $candidates = $positional[$cmd] }
        elseif ($wordToComplete.StartsWith('-') -and $options.ContainsKey($cmd)) { $candidates = $options[$cmd] }
    }
    $candidates | Where-Object { $_ -like "$wordToComplete*" } | ForEach-Object {
        [System.Management.Automation.CompletionResult]::new($_, $_, 'ParameterValue', $_)
    }
}
"#;
    format!(
        "{head}    $commands = {}\n    $options = @{{\n{options}    }}\n    \
         $positional = @{{\n{positional}    }}\n    $values = @{{\n{values}    }}\n{body}",
        ps_list(&names(commands))
    )
}
