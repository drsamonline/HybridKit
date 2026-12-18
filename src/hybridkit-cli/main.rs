//! HybridKit CLI entrypoint.

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use hybridkit_core as core;

mod wizard;

/// A command was used the wrong way, or does not exist.
const EXIT_USAGE: u8 = 2;
/// The command exists, but it did no work. Includes failures.
const EXIT_FAILURE: u8 = 1;
/// A missing or invalid input file.
const EXIT_INPUT: u8 = 3;
/// A rule refused the plan.
const EXIT_REFUSED: u8 = 7;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();

    if args.len() < 2 {
        print_usage();
        return ExitCode::SUCCESS;
    }

    let command = &args[1];

    match command.as_str() {
        "--help" | "-h" | "help" => {
            print_usage();
            ExitCode::SUCCESS
        }
        "--version" | "-v" | "version" => {
            println!(
                "{} {} — by {} ({})",
                core::tool_name(),
                core::tool_version(),
                core::tool_author(),
                core::tool_website_display()
            );
            ExitCode::SUCCESS
        }
        "info" => cmd_info(&args[2..]),
        "plan" => cmd_plan(&args[2..]),
        "wizard" => wizard::cmd_wizard(&args[2..]),
        "build" => cmd_build(&args[2..]),
        "rust" => cmd_rust(&args[2..]),
        "media" => cmd_media(&args[2..]),
        "multiboot" => cmd_multiboot(&args[2..]),
        "list" => cmd_list(&args[2..]),
        "shell" => cmd_shell(&args[2..]),
        "measure" => cmd_measure(&args[2..]),
        "doctor" => cmd_doctor(&args[2..]),
        "test" => cmd_test(&args[2..]),
        _ => {
            eprintln!("Unknown command: {command}");
            print_usage();
            ExitCode::from(EXIT_USAGE)
        }
    }
}

fn print_usage() {
    println!(
        "{} {} — by {} ({})",
        core::tool_name(),
        core::tool_version(),
        core::tool_author(),
        core::tool_website_display()
    );
    println!("Commands:");
    println!("  info       - probe an ISO/WIM/ESD");
    println!("  plan       - load, validate, and analyze a plan");
    println!("  wizard     - run the wizard");
    println!("  build      - apply a plan");
    println!("  rust       - list or install the Rust tools of a plan");
    println!("  media      - show boot extras and check/verify their files");
    println!("  multiboot  - stage a plan's multiboot lines");
    println!("  list       - list config items");
    println!("  shell      - show or open a helper folder");
    println!("  measure    - report image measurements");
    println!("  doctor     - check host tools, DISM, MSVC and Windows SDK");
    println!("  test       - run internal checks");
}

/// Read a plan file, or print the error and return exit code 3.
fn read_plan_or_exit(path: &str) -> Result<core::plan::Plan, ExitCode> {
    core::plan::read_plan(path).map_err(|error| {
        eprintln!("{}: {error}", core::tool_name());
        ExitCode::from(EXIT_INPUT)
    })
}

/// Check a plan against the rules and the config tree. On failure, print the
/// error and return the exit code to use.
fn validate_plan_or_exit(
    plan: &core::plan::Plan,
    config: &core::config::ConfigSet,
) -> Result<(), ExitCode> {
    let result = core::plan::validate(plan).and_then(|()| core::plan::validate_ids(plan, config));
    result.map_err(|error| {
        eprintln!("{}: {error}", core::tool_name());
        ExitCode::from(plan_error_code(&error))
    })
}

const LIST_SECTIONS: [&str; 10] = [
    "presets",
    "tools",
    "tags",
    "services",
    "boot",
    "checklist",
    "registry",
    "debloat",
    "replacements",
    "matrix",
];

/// Print `label (total): name count, name count`, with every name shown.
fn print_counts(label: &str, names: &[&str], values: &[&str]) {
    let parts: Vec<String> = names
        .iter()
        .map(|name| format!("{name} {}", values.iter().filter(|value| *value == name).count()))
        .collect();

    println!("{label} ({}): {}", values.len(), parts.join(", "));
}

/// Print a comma list, wrapped at about 96 characters.
fn print_list(label: &str, items: &[String]) {
    const WIDTH: usize = 96;

    let mut line = format!("{label} ({}):", items.len());
    for (index, item) in items.iter().enumerate() {
        let piece = if index == 0 {
            format!(" {item}")
        } else {
            format!(", {item}")
        };

        if line.len() + piece.len() > WIDTH && index > 0 {
            println!("{line}");
            line = format!("  {item}");
        } else {
            line.push_str(&piece);
        }
    }
    println!("{line}");
}

/// Find and load the config tree. On failure, print the error and return the
/// exit code to use.
pub(crate) fn load_config() -> Result<core::config::ConfigSet, ExitCode> {
    let Some(root) = core::config::ConfigRoot::discover() else {
        eprintln!(
            "{}: cannot find a config folder; set HYBRIDKIT_CONFIG",
            core::tool_name()
        );
        return Err(ExitCode::from(EXIT_FAILURE));
    };

    root.load().map_err(|error| {
        eprintln!("{}: {error}", core::tool_name());
        ExitCode::from(EXIT_FAILURE)
    })
}

/// Exit code for a plan error: 7 when a rule refused the plan, else 3.
pub(crate) fn plan_error_code(error: &core::plan::PlanError) -> u8 {
    if error.is_refusal() {
        EXIT_REFUSED
    } else {
        EXIT_INPUT
    }
}

fn cmd_list(args: &[String]) -> ExitCode {
    let section = args.first().map(String::as_str).unwrap_or("all");

    if section != "all" && !LIST_SECTIONS.contains(&section) {
        eprintln!(
            "Usage: hybridkit-cli list [all|{}]",
            LIST_SECTIONS.join("|")
        );
        return ExitCode::from(EXIT_USAGE);
    }

    let set = match load_config() {
        Ok(set) => set,
        Err(code) => return code,
    };

    println!("{}: config in {}", core::tool_name(), set.root.display());

    let show = |name: &str| section == "all" || section == name;

    if show("presets") {
        println!("presets ({})", set.presets.len());
        for preset in &set.presets {
            println!(
                "  {:<14}{:<9}{:<4}{:<9}{}",
                preset.id, preset.profile, preset.deep_tier, preset.safety, preset.name
            );
        }
    }

    if show("tools") {
        println!("rust tools ({})", set.rust_tools.len());
        if section == "tools" {
            for tool in &set.rust_tools {
                println!(
                    "  {:<18}{:<7}{:<8}{}",
                    tool.id, tool.category, tool.risk, tool.name
                );
            }
        } else {
            let groups = set.tools_per_category();
            let parts: Vec<String> = groups
                .iter()
                .map(|(category, ids)| format!("{category} {}", ids.len()))
                .collect();
            println!("  {}", parts.join(", "));
        }
    }

    if show("tags") {
        let ids: Vec<String> = set.keep_tags.iter().map(|tag| tag.id.clone()).collect();
        print_list("keep tags", &ids);
    }

    if show("services") {
        print_list("protected services", &set.protected_services);
        print_list("cosmetic services", &set.cosmetic_services);
    }

    if show("boot") {
        let extras: Vec<String> = set
            .boot_extras
            .iter()
            .map(|extra| format!("{} ({} MB, {})", extra.id, extra.size_mb, extra.source))
            .collect();
        print_list("boot extras", &extras);
    }

    if show("checklist") {
        let tiers: Vec<&str> = set
            .checklist_items
            .iter()
            .map(|item| item.tier.as_str())
            .collect();
        print_counts("checklist items", &["T0", "T1", "T2", "T3", "T4", "T5"], &tiers);
    }

    if show("registry") {
        println!(
            "registry: tweaks.json {} changes, extreme.json {} changes",
            set.tweaks.len(),
            set.extreme.len()
        );
    }

    if show("debloat") {
        if section == "debloat" {
            let lists = set.debloat.lists();
            println!("debloat groups ({})", core::wizard::DEBLOAT_GROUPS.len());
            for (group, list_name) in core::wizard::DEBLOAT_GROUPS {
                let items: Vec<String> = lists
                    .iter()
                    .find(|(name, _)| *name == list_name)
                    .map(|(_, items)| items.to_vec())
                    .unwrap_or_default();
                print_list(&format!("  {group}"), &items);
            }
            println!("Debloat choices take one of these group names, or any item id.");
        } else {
            let parts: Vec<String> = set
                .debloat
                .lists()
                .iter()
                .map(|(name, list)| format!("{name} {}", list.len()))
                .collect();
            println!("debloat: {}", parts.join(", "));
        }
    }

    if show("replacements") {
        let statuses: Vec<&str> = set
            .replacements
            .iter()
            .map(|entry| entry.status.as_str())
            .collect();
        print_counts("replacements", &["planned", "ready", "blocked"], &statuses);
        if section == "replacements" {
            for entry in &set.replacements {
                println!(
                    "  {:<22}{:<16}{:<14}{:<9}{}",
                    entry.id,
                    entry.strategy,
                    entry.tool.as_deref().unwrap_or("-"),
                    entry.status,
                    entry.windows_part
                );
            }
        }
    }

    if show("matrix") {
        let tiers: Vec<&str> = set.versions.iter().map(|version| version.tier.as_str()).collect();
        print_counts("support matrix", &["A", "B", "C"], &tiers);
        if section == "matrix" {
            for v in &set.versions {
                println!(
                    "  {:<22} {}-{}  tier {}  eol {}  {}",
                    v.id, v.build_min, v.build_max, v.tier, v.eol, v.name
                );
            }
        }
    }

    ExitCode::SUCCESS
}

/// Print the fields of a plan, one line each. `plan` and `wizard` share it.
pub(crate) fn print_plan_summary(plan: &core::plan::Plan) {
    for line in core::plan::summary_lines(plan) {
        println!("  {line}");
    }
}

fn cmd_plan(args: &[String]) -> ExitCode {
    let usage = "Usage: hybridkit-cli plan <plan.json> [--json]";
    if args.is_empty() || args.len() > 2 {
        eprintln!("{usage}");
        return ExitCode::from(EXIT_USAGE);
    }

    let mut path: Option<&String> = None;
    let mut as_json = false;
    for arg in args {
        if arg == "--json" {
            as_json = true;
        } else if arg.starts_with("--") {
            eprintln!("{}: unknown flag: {arg}\n{usage}", core::tool_name());
            return ExitCode::from(EXIT_USAGE);
        } else if path.is_none() {
            path = Some(arg);
        } else {
            eprintln!("{usage}");
            return ExitCode::from(EXIT_USAGE);
        }
    }
    let Some(path) = path else {
        eprintln!("{usage}");
        return ExitCode::from(EXIT_USAGE);
    };

    let plan = match read_plan_or_exit(path) {
        Ok(plan) => plan,
        Err(code) => return code,
    };

    let config = match load_config() {
        Ok(config) => config,
        Err(code) => return code,
    };

    // The rules first, then every id against the config tree.
    let result = core::plan::validate(&plan).and_then(|()| core::plan::validate_ids(&plan, &config));
    if as_json {
        return match result {
            Ok(()) => {
                let analysis = core::plan::analyze(&plan, &config);
                let payload = serde_json::json!({
                    "valid": true,
                    "plan": plan,
                    "analysis": analysis,
                });
                println!("{}", serde_json::to_string_pretty(&payload).unwrap_or_default());
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("{}: {error}", core::tool_name());
                ExitCode::from(plan_error_code(&error))
            }
        };
    }

    println!("{}: plan in {path}", core::tool_name());
    print_plan_summary(&plan);
    println!("  config: {}", config.root.display());

    match result {
        Ok(()) => {
            println!("  validation: ok");
            for line in core::plan::analyze(&plan, &config).lines() {
                println!("  {line}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            println!("  validation: refused");
            eprintln!("{}: {error}", core::tool_name());
            ExitCode::from(plan_error_code(&error))
        }
    }
}

fn cmd_build(args: &[String]) -> ExitCode {
    let usage = "Usage: hybridkit-cli build <plan.json> [build-dir] [--verify]";
    if args.is_empty() || args.len() > 3 {
        eprintln!("{usage}");
        return ExitCode::from(EXIT_USAGE);
    }

    let mut verify = false;
    let mut positional: Vec<&String> = Vec::new();
    for arg in args {
        if arg == "--verify" {
            verify = true;
        } else if arg.starts_with("--") {
            eprintln!("{}: unknown flag: {arg}\n{usage}", core::tool_name());
            return ExitCode::from(EXIT_USAGE);
        } else {
            positional.push(arg);
        }
    }
    if positional.is_empty() || positional.len() > 2 {
        eprintln!("{usage}");
        return ExitCode::from(EXIT_USAGE);
    }

    let plan_path = positional[0];
    let out_dir = match positional.get(1) {
        Some(dir) => std::path::PathBuf::from(dir),
        None => {
            let name = plan_path.strip_suffix(".json").unwrap_or(plan_path);
            std::path::PathBuf::from(format!("{name}.build"))
        }
    };

    if verify {
        return match core::build::verify_build_dir(&out_dir) {
            Ok(lines) => {
                for line in lines {
                    println!("{line}");
                }
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("{}: {error}", core::tool_name());
                ExitCode::from(EXIT_FAILURE)
            }
        };
    }

    let plan = match read_plan_or_exit(plan_path) {
        Ok(plan) => plan,
        Err(code) => return code,
    };

    let config = match load_config() {
        Ok(config) => config,
        Err(code) => return code,
    };

    println!("{}: build from {plan_path}", core::tool_name());
    print_plan_summary(&plan);
    println!("  config: {}", config.root.display());

    // A build only starts from a plan that passes every check.
    let result = core::plan::validate(&plan).and_then(|()| core::plan::validate_ids(&plan, &config));
    if let Err(error) = result {
        eprintln!("{}: {error}; nothing was built", core::tool_name());
        return ExitCode::from(plan_error_code(&error));
    }

    let report = match core::build::run(&plan, &config, &out_dir) {
        Ok(report) => report,
        Err(error) => {
            let code = match error {
                core::build::BuildError::Image(_) => EXIT_INPUT,
                _ => EXIT_FAILURE,
            };
            eprintln!("{}: {error}", core::tool_name());
            return ExitCode::from(code);
        }
    };

    for line in core::build::report_lines(&report) {
        println!("{line}");
    }
    ExitCode::SUCCESS
}

fn cmd_rust(args: &[String]) -> ExitCode {
    let usage = "Usage: hybridkit-cli rust [plan.json] [--install] [--winrust <file>]";
    let mut install = false;
    let mut winrust: Option<String> = None;
    let mut plan_arg: Option<String> = None;
    let mut position = 0;

    while position < args.len() {
        let arg = args[position].as_str();
        position += 1;

        if arg == "--install" {
            install = true;
        } else if arg == "--winrust" {
            let Some(value) = args.get(position) else {
                eprintln!("{}: --winrust needs a value\n{usage}", core::tool_name());
                return ExitCode::from(EXIT_USAGE);
            };
            position += 1;
            winrust = Some(value.clone());
        } else if arg.starts_with("--") {
            eprintln!("{}: unknown flag: {arg}\n{usage}", core::tool_name());
            return ExitCode::from(EXIT_USAGE);
        } else if plan_arg.is_none() {
            plan_arg = Some(arg.to_string());
        } else {
            eprintln!("{usage}");
            return ExitCode::from(EXIT_USAGE);
        }
    }

    if plan_arg.is_none() && (install || winrust.is_some()) {
        eprintln!("{}: --install and --winrust need a plan\n{usage}", core::tool_name());
        return ExitCode::from(EXIT_USAGE);
    }

    let config = match load_config() {
        Ok(config) => config,
        Err(code) => return code,
    };

    let Some(plan_path) = plan_arg else {
        for line in core::rust_tools::catalog_lines(&config) {
            println!("{line}");
        }
        return ExitCode::SUCCESS;
    };

    let plan = match read_plan_or_exit(&plan_path) {
        Ok(plan) => plan,
        Err(code) => return code,
    };
    if let Err(code) = validate_plan_or_exit(&plan, &config) {
        return code;
    }

    let steps = match core::rust_tools::install_steps(&plan, &config) {
        Ok(steps) => steps,
        Err(error) => {
            eprintln!("{}: {error}", core::tool_name());
            return ExitCode::from(EXIT_INPUT);
        }
    };

    println!("{}: rust tools from {plan_path}", core::tool_name());
    for line in core::rust_tools::plan_lines(&plan, &config) {
        println!("{line}");
    }
    for line in core::rust_tools::install_lines(&steps) {
        println!("{line}");
    }

    if !install {
        println!("Nothing was run. Add --install to run these steps.");
        return ExitCode::SUCCESS;
    }

    // Check the WinRust file hash before anything runs, when the config has
    // a hash.
    if plan.rust.enabled && plan.rust.tools.iter().any(|id| id == "winrust") {
        let expected = core::rust_tools::winrust_expectation(&config);
        if expected.expected_sha256.is_none() {
            println!("WinRust SHA-256: not checked; no hash is set in the config");
        } else {
            let file = winrust
                .clone()
                .unwrap_or_else(|| expected.path.clone());
            let path = std::path::Path::new(&file);
            match core::rust_tools::check_winrust(&config, path) {
                Ok(core::rust_tools::HashCheck::Match) => {
                    println!("WinRust SHA-256: match ({file})");
                }
                Ok(core::rust_tools::HashCheck::NotChecked) => {
                    println!(
                        "WinRust SHA-256: not checked; the hash in the config is not a SHA-256 value"
                    );
                }
                Ok(core::rust_tools::HashCheck::Mismatch) => {
                    eprintln!(
                        "{}: Refused: WinRust SHA-256 does not match the hash in the config ({file})",
                        core::tool_name()
                    );
                    return ExitCode::from(EXIT_REFUSED);
                }
                Err(error) => {
                    eprintln!("{}: cannot read {file}: {error}", core::tool_name());
                    return ExitCode::from(EXIT_INPUT);
                }
            }
        }
    } else if winrust.is_some() {
        println!("WinRust SHA-256: not checked; the plan does not name winrust");
    }

    let mut failed = 0;
    for step in &steps {
        match &step.step {
            core::rust_tools::InstallStep::Manual { .. } => {
                println!("  {}: {}", step.id, step.step.describe());
            }
            core::rust_tools::InstallStep::Run { program, args } => {
                match std::process::Command::new(program).args(args).status() {
                    Ok(status) if status.success() => println!("  {}: ok", step.id),
                    Ok(status) => {
                        failed += 1;
                        println!("  {}: failed with exit code {:?}", step.id, status.code());
                    }
                    Err(error) => {
                        failed += 1;
                        println!("  {}: failed: cannot start {program}: {error}", step.id);
                    }
                }
            }
        }
    }

    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        eprintln!("{}: {failed} install steps failed", core::tool_name());
        ExitCode::from(EXIT_FAILURE)
    }
}

fn cmd_media(args: &[String]) -> ExitCode {
    let usage = "Usage: hybridkit-cli media [plan.json] [media-dir] [--verify]";
    let mut verify = false;
    let mut positional: Vec<&String> = Vec::new();
    for arg in args {
        if arg == "--verify" {
            verify = true;
        } else if arg.starts_with("--") {
            eprintln!("{}: unknown flag: {arg}\n{usage}", core::tool_name());
            return ExitCode::from(EXIT_USAGE);
        } else {
            positional.push(arg);
        }
    }

    if positional.len() > 2 || (verify && positional.is_empty()) {
        eprintln!("{usage}");
        return ExitCode::from(EXIT_USAGE);
    }

    let config = match load_config() {
        Ok(config) => config,
        Err(code) => return code,
    };

    let Some(plan_path) = positional.first() else {
        for line in core::bootmedia::catalog_lines(&config) {
            println!("{line}");
        }
        println!("Boot media folder: bootmedia");
        return ExitCode::SUCCESS;
    };

    let plan = match read_plan_or_exit(plan_path) {
        Ok(plan) => plan,
        Err(code) => return code,
    };
    if let Err(code) = validate_plan_or_exit(&plan, &config) {
        return code;
    }

    let folder = positional
        .get(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("bootmedia"));
    println!("{}: boot media for {plan_path}", core::tool_name());
    for line in core::bootmedia::plan_lines(&plan, &config, &folder) {
        println!("{line}");
    }
    if verify {
        for line in core::bootmedia::verify_lines(&plan, &config, &folder) {
            println!("{line}");
        }
    }
    ExitCode::SUCCESS
}

fn cmd_multiboot(args: &[String]) -> ExitCode {
    if args.is_empty() || args.len() > 2 {
        eprintln!("Usage: hybridkit-cli multiboot <plan.json> [out-dir]");
        return ExitCode::from(EXIT_USAGE);
    }

    let config = match load_config() {
        Ok(config) => config,
        Err(code) => return code,
    };
    let plan_path = &args[0];
    let out_dir = match args.get(1) {
        Some(dir) => PathBuf::from(dir),
        None => {
            let name = plan_path.strip_suffix(".json").unwrap_or(plan_path);
            PathBuf::from(format!("{name}.multiboot"))
        }
    };

    let plan = match read_plan_or_exit(plan_path) {
        Ok(plan) => plan,
        Err(code) => return code,
    };
    if let Err(code) = validate_plan_or_exit(&plan, &config) {
        return code;
    }

    match core::multiboot::run(&plan, &config, &out_dir) {
        Ok(report) => {
            println!("{}: multiboot from {plan_path}", core::tool_name());
            for line in &report.lines {
                println!("{line}");
            }
            println!("Multiboot folder: {}", report.out_dir.display());
            println!("File: {}", report.file.display());
            ExitCode::SUCCESS
        }
        Err(error @ (core::multiboot::MultibootError::NoMultiboot | core::multiboot::MultibootError::BadMode(_))) => {
            eprintln!("{}: {error}", core::tool_name());
            ExitCode::from(EXIT_INPUT)
        }
        Err(error) => {
            eprintln!("{}: {error}", core::tool_name());
            ExitCode::from(EXIT_FAILURE)
        }
    }
}

fn cmd_shell(args: &[String]) -> ExitCode {
    let usage = "Usage: hybridkit-cli shell [--open] [folder]";
    let mut open = false;
    let mut folder: Option<String> = None;

    for arg in args {
        if arg == "--open" {
            open = true;
        } else if arg.starts_with("--") {
            eprintln!("{}: unknown flag: {arg}\n{usage}", core::tool_name());
            return ExitCode::from(EXIT_USAGE);
        } else if folder.is_none() {
            folder = Some(arg.clone());
        } else {
            eprintln!("{usage}");
            return ExitCode::from(EXIT_USAGE);
        }
    }

    let folder = match folder {
        Some(folder) => PathBuf::from(folder),
        None => match load_config() {
            Ok(config) => config.root,
            Err(code) => return code,
        },
    };

    if !folder.is_dir() {
        eprintln!(
            "{}: folder does not exist: {}",
            core::tool_name(),
            folder.display()
        );
        return ExitCode::from(EXIT_INPUT);
    }

    println!("Shell folder: {}", folder.display());
    if !open {
        println!("Not opened. Add --open to start a command prompt in this folder.");
        return ExitCode::SUCCESS;
    }

    match std::process::Command::new("cmd")
        .arg("/K")
        .current_dir(&folder)
        .spawn()
    {
        Ok(_) => {
            println!("Opened a new command prompt.");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{}: cannot start cmd: {error}", core::tool_name());
            ExitCode::from(EXIT_FAILURE)
        }
    }
}

fn cmd_doctor(args: &[String]) -> ExitCode {
    if !args.is_empty() {
        eprintln!("Usage: hybridkit-cli doctor");
        return ExitCode::from(EXIT_USAGE);
    }

    let config = core::config::ConfigRoot::discover().and_then(|root| root.load().ok());
    let items = core::doctor::run(config.as_ref());
    println!("{}: host & toolchain diagnostics", core::tool_name());
    for item in &items {
        println!("  {}", item.line());
    }
    let warns = items.iter().filter(|item| !item.ok).count();
    println!(
        "{} checks: {} ok, {warns} warning(s)",
        items.len(),
        items.len() - warns
    );
    if config.is_some() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(EXIT_FAILURE)
    }
}

fn cmd_measure(args: &[String]) -> ExitCode {
    if args.len() != 1 {
        eprintln!("Usage: hybridkit-cli measure <iso|wim|esd>");
        return ExitCode::from(EXIT_USAGE);
    }

    match core::image::measure(&args[0]) {
        Ok(report) => {
            for line in report.lines() {
                println!("{line}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{}: {error}", core::tool_name());
            ExitCode::from(EXIT_INPUT)
        }
    }
}

fn cmd_test(args: &[String]) -> ExitCode {
    if !args.is_empty() {
        eprintln!("Usage: hybridkit-cli test");
        return ExitCode::from(EXIT_USAGE);
    }

    let config = match load_config() {
        Ok(config) => config,
        Err(code) => return code,
    };

    println!(
        "{}: internal checks (config in {})",
        core::tool_name(),
        config.root.display()
    );
    let checks = core::selftest::run(&config);
    let failed = checks.iter().filter(|check| !check.ok).count();
    for check in &checks {
        println!("  {}", check.line());
    }
    println!(
        "{} checks: {} ok, {failed} failed",
        checks.len(),
        checks.len() - failed
    );

    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(EXIT_FAILURE)
    }
}

fn cmd_info(args: &[String]) -> ExitCode {
    if args.is_empty() {
        eprintln!("Usage: hybridkit-cli info <iso|wim|esd>");
        return ExitCode::from(EXIT_USAGE);
    }

    let path = &args[0];
    let config = core::config::ConfigRoot::discover().and_then(|root| root.load().ok());

    match core::image::probe(path) {
        Ok(info) => {
            for line in info.summary() {
                println!("{line}");
            }
            if let Some(cfg) = &config {
                for ed in &info.editions {
                    if let Some(build) = ed.build_number() {
                        if let Some(ver) = cfg.match_version(build, &ed.name) {
                            println!(
                                "    matrix match (edition {}): {} [tier {}, eol {}, os {}]",
                                ed.index,
                                ver.id,
                                ver.tier,
                                ver.eol,
                                ver.os_family()
                            );
                        }
                    }
                }
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{}: {error}", core::tool_name());
            ExitCode::from(EXIT_FAILURE)
        }
    }
}
