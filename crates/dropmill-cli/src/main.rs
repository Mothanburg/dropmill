use anyhow::{Result, ensure};
use clap::{Arg, ArgMatches, Args, Command, FromArgMatches};
use dropmill_core::*;
use dropmill_i18n::{Language, set_language, t, tr};
use dropmill_tools::*;
use serde_json::json;
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Args)]
struct Common {
    #[arg(help = tr("cli.help_paths"))]
    paths: Vec<PathBuf>,
    #[arg(short, long, help = tr("cli.help_output"))]
    output: Option<PathBuf>,
    #[arg(short, long, help = tr("cli.help_recursive"))]
    recursive: bool,
    #[arg(long, default_value = "listed", value_parser = ["listed", "name", "path", "modified"])]
    sort: String,
    #[arg(long, help = tr("cli.help_reverse"))]
    reverse: bool,
    #[arg(long, help = tr("cli.help_files_from"))]
    files_from: Option<PathBuf>,
    #[arg(short, long, help = tr("cli.help_jobs"))]
    jobs: Option<usize>,
    #[arg(short = 'n', long, help = tr("cli.help_dry_run"))]
    dry_run: bool,
    #[arg(long, help = tr("cli.help_json"))]
    json: bool,
    #[arg(long, help = tr("cli.help_quiet"))]
    quiet: bool,
    #[arg(long, help = tr("cli.help_ffmpeg_dir"))]
    ffmpeg_dir: Option<PathBuf>,
}

#[derive(Args)]
struct Map {
    #[arg(long, help = tr("cli.help_suffix"))]
    suffix: Option<String>,
    #[arg(long, requires = "output", help = tr("cli.help_preserve_dirs"))]
    preserve_dirs: bool,
}

fn command() -> Command {
    let mut cli = Command::new("dropmill")
        .version(env!("CARGO_PKG_VERSION"))
        .about(tr("cli.about"))
        .subcommand_required(true);
    for &tool in TOOLS {
        let d = tool.descriptor();
        let mut cmd = Common::augment_args(Command::new(d.id).about(d.description()));
        if tool.map() {
            cmd = Map::augment_args(cmd);
        }
        for f in d.parameter_spec {
            let mut arg = Arg::new(f.key).long(f.key).help(f.label());
            let values = f.all_choices();
            if !values.is_empty() {
                arg = arg.value_parser(values);
            }
            let hint = match f.kind {
                Kind::Size => "auto|original|px",
                Kind::Fps(true) => "auto|original|fps",
                Kind::Fps(false) => "auto|fps",
                _ => f.key,
            };
            arg = arg.value_name(hint);
            let range = match f.kind {
                Kind::Size => Some("2–32768 px".into()),
                Kind::Fps(_) => Some("0 < fps ≤ 240".into()),
                Kind::Number(lo, hi) => Some(format!("{lo}–{hi}")),
                _ => None,
            };
            if let Some(range) = range {
                arg = arg.help(format!("{} ({range})", f.label()));
            }
            if let Kind::Audio = f.kind {
                cmd = cmd.arg(
                    Arg::new("no-audio")
                        .help(tr("cli.help_no_audio"))
                        .long("no-audio")
                        .action(clap::ArgAction::SetTrue)
                        .conflicts_with(f.key),
                );
            }
            cmd = cmd.arg(arg);
        }
        cli = cli.subcommand(cmd);
    }
    cli
}

fn settings(tool: Tool, args: &ArgMatches, c: &Common) -> Result<Settings> {
    let mut s = Settings::new(tool);
    for f in tool.0.parameter_spec {
        if let Some(v) = args.get_one::<String>(f.key) {
            s.values.insert(f.key, v.clone());
        }
        if matches!(f.kind, Kind::Audio) && args.get_flag("no-audio") {
            s.values.insert(f.key, "none".into());
        }
    }
    s.media.directory = c.ffmpeg_dir.clone();
    s.jobs = c.jobs.unwrap_or(s.jobs);
    if tool.map() {
        let m = Map::from_arg_matches(args)?;
        s.output = Destination {
            dir: c.output.clone(),
            suffix: m.suffix,
            preserve: m.preserve_dirs,
            name: None,
        };
        ensure!(
            c.output.is_some() || s.output.suffix.as_ref().is_none_or(|v| valid_name(v)),
            "{}",
            tr("errors.invalid_suffix")
        );
    } else if let Some(path) = &c.output {
        s.set_path(path, false)?;
    }
    ensure!(
        !c.paths.is_empty() || c.files_from.is_some(),
        "{}",
        tr("cli.provide_inputs")
    );
    s.validate()?;
    Ok(s)
}

fn run(c: &Common, s: Settings, task: &Task) -> Result<u8> {
    let mut paths = c.paths.clone();
    if let Some(p) = &c.files_from {
        let mut list = String::new();
        if p == Path::new("-") {
            std::io::stdin().read_to_string(&mut list)?;
        } else {
            list = std::fs::read_to_string(p)?;
        }
        paths.extend(
            list.trim_start_matches('\u{feff}')
                .lines()
                .filter(|s| !s.is_empty())
                .map(PathBuf::from),
        );
    }
    let mut inputs = Inputs::default();
    let extensions = s.tool().descriptor().input_spec.extensions;
    let rejected = inputs.append(&paths, extensions, c.recursive, false, &task.cancel)?;
    for n in &rejected {
        if !c.quiet {
            eprintln!("{} · {}", n.path.display(), n.reason);
        }
    }
    ensure!(
        !inputs.files.is_empty(),
        "{}. {}",
        t!("cli.no_valid_input", formats = extensions.join(", ")),
        rejected.first().map_or(String::new(), |n| format!(
            "{} {}",
            n.path.display(),
            n.reason
        ))
    );
    inputs.sort(match c.sort.as_str() {
        "name" => Sort::Name,
        "modified" => Sort::Modified,
        "path" => Sort::Path,
        _ => Sort::Listed,
    });
    if c.reverse {
        inputs.files.reverse();
    }
    let sources = probe(&inputs.files, &s, task)?;
    let plan = plan(&inputs, &sources, &s, task)?;
    for item in &plan.items {
        if !c.quiet
            && let Some(w) = &item.warning
        {
            eprintln!("{} · {w}", item.source.input.path.display());
        }
    }
    if c.dry_run {
        if c.json {
            println!(
                "{}",
                json!({"status": if sources.iter().any(|s| s.error.is_some()) { "invalid_input" } else { "ready" }, "plan": plan, "rejected": rejected})
            );
        } else {
            println!(
                "{} · {} · {:?}",
                plan.tool.descriptor().id,
                plan.encoder,
                plan.options
            );
            for item in &plan.items {
                println!(
                    "{} → {}  {}×{}  {:?} fps  {}",
                    item.source.input.path.display(),
                    item.output.display(),
                    item.width,
                    item.height,
                    item.fps,
                    item.source.error.as_deref().unwrap_or("")
                );
            }
        }
        return Ok(if sources.iter().any(|s| s.error.is_some()) {
            1
        } else {
            0
        });
    }
    let report = plan.execute(task)?;
    if c.json {
        println!(
            "{}",
            json!({"status": report.status, "results": report.results, "plan": plan, "rejected": rejected})
        );
    } else {
        for r in &report.results {
            if let Some(p) = &r.output {
                println!("{}", p.display());
                if !c.quiet && !r.message.is_empty() {
                    eprintln!("{}", r.message);
                }
            } else {
                eprintln!("{}", r.message);
            }
        }
    }
    Ok(match report.status {
        Status::Success => 0,
        Status::Cancelled => 130,
        _ => 1,
    })
}

fn main() -> ExitCode {
    set_language(Language::System);
    let args = match command().try_get_matches() {
        Ok(cli) => cli,
        Err(err) if err.use_stderr() && std::env::args_os().any(|a| a == "--json") => {
            println!(
                "{}",
                json!({"error": err.to_string(), "code": 2, "status": "invalid_arguments"})
            );
            return ExitCode::from(2);
        }
        Err(err) => err.exit(),
    };
    let (id, args) = args.subcommand().unwrap();
    let tool = *TOOLS.iter().find(|t| t.0.id == id).unwrap();
    let c = &Common::from_arg_matches(args).unwrap();
    let quiet = c.quiet;
    let task = Task::new(move |e| {
        if !quiet {
            match e {
                Event::Phase(i, s) => eprintln!(
                    "{} {}",
                    i.map_or(String::new(), |i| format!("[{}]", i + 1)),
                    s.label()
                ),
                Event::Progress(i, p) => eprintln!("[{}] {:.1}%", i + 1, (p * 100.).min(99.9)),
                Event::Finished(r) if r.status == Status::Success => {
                    eprintln!("[{}] 100%", r.index + 1);
                }
                Event::Finished(_) => {}
            }
        }
    });
    let cancel = task.cancel.clone();
    let error = |e: anyhow::Error, code: u8| {
        if c.json {
            println!(
                "{}",
                json!({"tool": id, "error": format!("{e:#}"), "code": code, "status": match code { 2 => "invalid_arguments", 130 => "cancelled", _ => "failed" }})
            );
        } else {
            eprintln!("{e:#}");
        }
        ExitCode::from(code)
    };
    if let Err(e) = ctrlc::set_handler(move || cancel.stop()) {
        return error(e.into(), 1);
    }
    let s = match settings(tool, args, c) {
        Ok(v) => v,
        Err(e) => return error(e, 2),
    };
    match run(c, s, &task) {
        Ok(code) => ExitCode::from(code),
        Err(e) => error(e, if task.cancel.stopped() { 130 } else { 1 }),
    }
}
