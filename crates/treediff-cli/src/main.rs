use anyhow::{Context, Result, bail};
use clap::{Parser, ValueEnum};
use serde::Deserialize;
use std::fs;
use std::io::{BufRead, IsTerminal};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use treediff_core::verify_reconstruction;
use treediff_lang::{LanguageId, ParseConfig, parse_source};
use treediff_match::{MatchConfig, diff_trees};
use treediff_render::{OutputFormat, RenderOptions, render_file_diff, render_repo_diff};
use treediff_repo::{RepoDiffOptions, diff_directories, diff_git_revisions};

#[derive(Clone, Copy, Debug, ValueEnum)]
enum FormatArg {
    Inline,
    SideBySide,
    Unified,
    Summary,
    Json,
    Patch,
}

impl From<FormatArg> for OutputFormat {
    fn from(v: FormatArg) -> Self {
        match v {
            FormatArg::Inline => OutputFormat::Inline,
            FormatArg::SideBySide => OutputFormat::SideBySide,
            FormatArg::Unified => OutputFormat::Unified,
            FormatArg::Summary => OutputFormat::Summary,
            FormatArg::Json => OutputFormat::Json,
            FormatArg::Patch => OutputFormat::Patch,
        }
    }
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum ColorArg {
    Auto,
    Always,
    Never,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct FileConfig {
    format: Option<String>,
    min_similarity: Option<f32>,
    max_bytes: Option<usize>,
    detect_cross_file_moves: Option<bool>,
    detect_refactorings: Option<bool>,
}

#[derive(Parser, Debug)]
#[command(
    name = "treediff",
    version,
    about = "Next-generation structural code intelligence and AST diff engine"
)]
struct Cli {
    /// Positional paths: <OLD> <NEW>, or Git external diff 7-arg form.
    paths: Vec<String>,

    /// Output format.
    #[arg(short = 'f', long, value_enum, default_value_t = FormatArg::Inline)]
    format: FormatArg,

    /// Force a specific language parser (e.g. rust, python, ts, go, json).
    #[arg(short = 'l', long)]
    lang: Option<String>,

    /// Color output mode.
    #[arg(long, value_enum, default_value_t = ColorArg::Auto)]
    color: ColorArg,

    /// Terminal width for side-by-side layout.
    #[arg(short = 'w', long, default_value_t = 120)]
    width: usize,

    /// Compare Git revisions: `--git REV1 [REV2]`.
    #[arg(long)]
    git: bool,

    /// Repository root when using `--git`.
    #[arg(long, default_value = ".")]
    repo: PathBuf,

    /// Disable cross-file move detection in directory/git mode.
    #[arg(long)]
    no_cross_file_moves: bool,

    /// Minimum structural similarity threshold [0.0..1.0].
    #[arg(long)]
    min_similarity: Option<f32>,

    /// Maximum single-file input size in bytes.
    #[arg(long)]
    max_bytes: Option<usize>,

    /// Verify lossless byte reconstruction invariant and fail if violated.
    #[arg(long)]
    verify: bool,

    /// Exit with code 1 when differences are found (0 when identical).
    #[arg(long)]
    exit_code: bool,

    /// Optional JSON configuration file path (defaults to .treediff.json if present).
    #[arg(short = 'c', long)]
    config: Option<PathBuf>,

    /// Process batch JSONL pairs (`{"left": "...", "right": "..."}`) from a file (or `-` for stdin).
    #[arg(long)]
    batch: Option<String>,

    /// List all supported languages and exit.
    #[arg(long)]
    languages: bool,
}

#[derive(Deserialize)]
struct BatchLine {
    left: PathBuf,
    right: PathBuf,
    lang: Option<String>,
}

fn main() -> ExitCode {
    match run() {
        Ok(has_diff) => {
            if has_diff {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(e) => {
            eprintln!("treediff error: {e:#}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<bool> {
    let cli = Cli::parse();

    if cli.languages {
        println!("Supported languages:");
        for l in LanguageId::supported_languages() {
            println!("  - {}", l.as_str());
        }
        return Ok(false);
    }

    let file_cfg = load_config(cli.config.as_deref())?;
    let use_color = match cli.color {
        ColorArg::Always => true,
        ColorArg::Never => false,
        ColorArg::Auto => std::io::stdout().is_terminal(),
    };

    let format = if matches!(cli.format, FormatArg::Inline) {
        if let Some(f) = file_cfg.format.as_deref() {
            match f {
                "side-by-side" => OutputFormat::SideBySide,
                "unified" => OutputFormat::Unified,
                "summary" => OutputFormat::Summary,
                "json" => OutputFormat::Json,
                "patch" => OutputFormat::Patch,
                _ => OutputFormat::Inline,
            }
        } else {
            OutputFormat::Inline
        }
    } else {
        cli.format.into()
    };

    let forced_lang = match cli.lang.as_deref() {
        Some(name) => Some(
            LanguageId::from_name(name)
                .with_context(|| format!("unknown language `{name}`; run `--languages`"))?,
        ),
        None => None,
    };

    let parse_config = ParseConfig {
        max_bytes: cli
            .max_bytes
            .or(file_cfg.max_bytes)
            .unwrap_or(16 * 1024 * 1024),
        ..Default::default()
    };
    let match_config = MatchConfig {
        min_similarity: cli
            .min_similarity
            .or(file_cfg.min_similarity)
            .unwrap_or(0.45),
        detect_refactorings: file_cfg.detect_refactorings.unwrap_or(true),
        ..Default::default()
    };

    let render_opts = RenderOptions {
        format,
        use_color,
        width: cli.width,
        show_stats: true,
    };

    // Batch mode
    if let Some(batch_src) = &cli.batch {
        return run_batch(
            batch_src,
            forced_lang,
            parse_config,
            match_config,
            cli.verify,
            cli.exit_code,
        );
    }

    // Git revision mode
    if cli.git {
        if cli.paths.is_empty() || cli.paths.len() > 2 {
            bail!("--git requires 1 or 2 revision arguments: `treediff --git REV1 [REV2]`");
        }
        let rev_a = &cli.paths[0];
        let rev_b = cli.paths.get(1).map(|s| s.as_str());
        let opts = RepoDiffOptions {
            parse_config,
            match_config,
            forced_lang,
            detect_cross_file_moves: !cli.no_cross_file_moves
                && file_cfg.detect_cross_file_moves.unwrap_or(true),
        };
        let repo_res = diff_git_revisions(&cli.repo, rev_a, rev_b, &opts)?;
        println!("{}", render_repo_diff(&repo_res, render_opts));
        return Ok(cli.exit_code && repo_res.total_files_changed > 0);
    }

    // Git external diff driver 7-arg protocol:
    // path old-file old-hex old-mode new-file new-hex new-mode
    if cli.paths.len() == 7 {
        let display_path = &cli.paths[0];
        let old_file = Path::new(&cli.paths[1]);
        let new_file = Path::new(&cli.paths[4]);
        let left_src = read_text_or_empty(old_file)?;
        let right_src = read_text_or_empty(new_file)?;
        let hint_path = Path::new(display_path);
        let lt = parse_source(left_src.clone(), Some(hint_path), forced_lang, parse_config)?;
        let rt = parse_source(
            right_src.clone(),
            Some(hint_path),
            forced_lang,
            parse_config,
        )?;
        let res = diff_trees(
            &lt,
            &rt,
            &format!("a/{display_path}"),
            &format!("b/{display_path}"),
            match_config,
        );
        if cli.verify {
            verify_reconstruction(&left_src, &right_src, &res.text_edits)?;
        }
        println!(
            "{}",
            render_file_diff(&res, &left_src, &right_src, render_opts)
        );
        // Git external diff drivers must exit 0 unless --exit-code was explicitly asked
        return Ok(cli.exit_code && !res.identical);
    }

    if cli.paths.len() != 2 {
        bail!(
            "expected <OLD> <NEW> (two paths), or `--git REV1 [REV2]`, or 7-arg GIT_EXTERNAL_DIFF"
        );
    }

    let left_p = Path::new(&cli.paths[0]);
    let right_p = Path::new(&cli.paths[1]);

    if left_p.is_dir() && right_p.is_dir() {
        let opts = RepoDiffOptions {
            parse_config,
            match_config,
            forced_lang,
            detect_cross_file_moves: !cli.no_cross_file_moves
                && file_cfg.detect_cross_file_moves.unwrap_or(true),
        };
        let repo_res = diff_directories(left_p, right_p, &opts)?;
        println!("{}", render_repo_diff(&repo_res, render_opts));
        return Ok(cli.exit_code && repo_res.total_files_changed > 0);
    }

    let left_src = read_text_or_empty(left_p)?;
    let right_src = read_text_or_empty(right_p)?;
    let (lt, rt) = if left_src.len() + right_src.len() >= 65_536 {
        let (r1, r2) = rayon::join(
            || parse_source(left_src.clone(), Some(left_p), forced_lang, parse_config),
            || parse_source(right_src.clone(), Some(right_p), forced_lang, parse_config),
        );
        (r1?, r2?)
    } else {
        (
            parse_source(left_src.clone(), Some(left_p), forced_lang, parse_config)?,
            parse_source(right_src.clone(), Some(right_p), forced_lang, parse_config)?,
        )
    };
    let res = diff_trees(&lt, &rt, &cli.paths[0], &cli.paths[1], match_config);
    if cli.verify {
        verify_reconstruction(&left_src, &right_src, &res.text_edits)?;
    }
    println!(
        "{}",
        render_file_diff(&res, &left_src, &right_src, render_opts)
    );
    Ok(cli.exit_code && !res.identical)
}

fn run_batch(
    batch_src: &str,
    forced_lang: Option<LanguageId>,
    parse_config: ParseConfig,
    match_config: MatchConfig,
    verify: bool,
    exit_code: bool,
) -> Result<bool> {
    let reader: Box<dyn BufRead> = if batch_src == "-" {
        Box::new(std::io::BufReader::new(std::io::stdin()))
    } else {
        Box::new(std::io::BufReader::new(fs::File::open(batch_src)?))
    };

    let mut any_diff = false;
    for line in reader.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let item: BatchLine = serde_json::from_str(&line)?;
        let lang = item
            .lang
            .as_deref()
            .and_then(LanguageId::from_name)
            .or(forced_lang);
        let ls = read_text_or_empty(&item.left)?;
        let rs = read_text_or_empty(&item.right)?;
        let lt = parse_source(ls.clone(), Some(&item.left), lang, parse_config)?;
        let rt = parse_source(rs.clone(), Some(&item.right), lang, parse_config)?;
        let res = diff_trees(
            &lt,
            &rt,
            &item.left.display().to_string(),
            &item.right.display().to_string(),
            match_config.clone(),
        );
        if verify {
            verify_reconstruction(&ls, &rs, &res.text_edits)?;
        }
        if !res.identical {
            any_diff = true;
        }
        println!("{}", serde_json::to_string(&res)?);
    }
    Ok(exit_code && any_diff)
}

fn read_text_or_empty(path: &Path) -> Result<String> {
    if path.as_os_str() == "/dev/null" || path.as_os_str() == "NUL" || !path.exists() {
        return Ok(String::new());
    }
    let bytes = fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
    if bytes[..bytes.len().min(8192)].contains(&0) {
        bail!(
            "binary file not supported for structural diff: {}",
            path.display()
        );
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn load_config(explicit: Option<&Path>) -> Result<FileConfig> {
    if let Some(p) = explicit {
        let s = fs::read_to_string(p)
            .with_context(|| format!("failed to read config {}", p.display()))?;
        return Ok(serde_json::from_str(&s)?);
    }
    let default = Path::new(".treediff.json");
    if default.exists() {
        let s = fs::read_to_string(default)?;
        return Ok(serde_json::from_str(&s)?);
    }
    Ok(FileConfig::default())
}
