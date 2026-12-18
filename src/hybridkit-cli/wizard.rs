//! The `wizard` command: answers in, plan out.
//!
//! With no flags it asks questions. With any flag it asks nothing and fills
//! the missing values from the defaults.

use std::io::{BufRead, Write};
use std::process::ExitCode;

use hybridkit_core as core;

use crate::{load_config, plan_error_code, print_plan_summary, EXIT_FAILURE, EXIT_INPUT, EXIT_USAGE};

const USAGE: &str = "Usage: hybridkit-cli wizard [plan.json] [--kind iso|wim|esd] [--image <path>] [--index <n>] [--os auto|win10|win11] [--preset <id>] [--profile lean|extreme] [--tier T0..T4] [--keep a,b] [--debloat apps,services] [--deep a,b] [--tweaks none|a,b] [--rust none|cli|all] [--tools a,b] [--extras a,b] [--multiboot-mode separate|combined] [--multiboot-sources a,b] [--reset-base] [--out plan.json]";

/// Print a prompt and read one line. `None` means the input ended.
fn ask(prompt: &str) -> Option<String> {
    print!("{prompt}");
    let _ = std::io::stdout().flush();

    let mut line = String::new();
    let stdin = std::io::stdin();
    match stdin.lock().read_line(&mut line) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(line.trim().to_string()),
    }
}

/// Ask until the answer is empty (use the default) or one of `allowed`.
fn ask_choice(prompt: &str, allowed: &[&str], default: &str) -> Option<String> {
    loop {
        let answer = ask(prompt)?;
        if answer.is_empty() {
            return Some(default.to_string());
        }
        if allowed.contains(&answer.as_str()) {
            return Some(answer);
        }
        eprintln!("  choose one of: {}", allowed.join(", "));
    }
}

use core::wizard::{index_for, parse_list, parse_names};

/// Print an error line and return the exit code.
fn exit_with(code: u8, message: impl std::fmt::Display) -> ExitCode {
    eprintln!("{}: {message}", core::tool_name());
    ExitCode::from(code)
}

fn input_ended() -> ExitCode {
    exit_with(
        EXIT_INPUT,
        "input ended before the wizard finished; no plan written",
    )
}

fn usage_error(message: &str) -> ExitCode {
    eprintln!("{}: {message}\n{USAGE}", core::tool_name());
    ExitCode::from(EXIT_USAGE)
}

/// Flag values, before defaults are filled in.
#[derive(Default)]
struct WizardFlags {
    out: Option<String>,
    kind: Option<String>,
    image: Option<String>,
    index: Option<String>,
    target_os: Option<String>,
    preset: Option<String>,
    profile: Option<String>,
    tier: Option<String>,
    keep: Option<Vec<String>>,
    debloat: Option<Vec<String>>,
    deep: Option<Vec<String>>,
    tweaks: Option<Vec<String>>,
    rust: Option<String>,
    tools: Option<Vec<String>>,
    extras: Option<Vec<String>>,
    multiboot_mode: Option<String>,
    multiboot_sources: Option<Vec<String>>,
    reset_base: bool,
    /// True when at least one `--` flag was given.
    any: bool,
}

fn parse_flags(args: &[String]) -> Result<WizardFlags, String> {
    let mut flags = WizardFlags::default();
    let mut position = 0;

    while position < args.len() {
        let arg = args[position].as_str();
        position += 1;

        if arg == "--reset-base" {
            flags.reset_base = true;
            flags.any = true;
            continue;
        }

        let takes_value = matches!(
            arg,
            "--out"
                | "--kind"
                | "--image"
                | "--index"
                | "--os"
                | "--preset"
                | "--profile"
                | "--tier"
                | "--keep"
                | "--debloat"
                | "--deep"
                | "--tweaks"
                | "--rust"
                | "--tools"
                | "--extras"
                | "--multiboot-mode"
                | "--multiboot-sources"
        );

        if takes_value {
            let Some(value) = args.get(position) else {
                return Err(format!("{arg} needs a value"));
            };
            position += 1;
            let value = value.clone();

            match arg {
                "--out" => flags.out = Some(value),
                "--kind" => flags.kind = Some(value),
                "--image" => flags.image = Some(value),
                "--index" => flags.index = Some(value),
                "--os" => flags.target_os = Some(value.to_lowercase()),
                "--preset" => flags.preset = Some(value),
                "--profile" => flags.profile = Some(value),
                "--tier" => flags.tier = Some(value),
                "--keep" => flags.keep = Some(parse_list(&value)),
                "--debloat" => flags.debloat = Some(parse_names(&value)),
                "--deep" => flags.deep = Some(parse_list(&value)),
                "--tweaks" => {
                    flags.tweaks = Some(if value.trim().eq_ignore_ascii_case("none") {
                        Vec::new()
                    } else {
                        parse_names(&value)
                    });
                }
                "--rust" => flags.rust = Some(value),
                "--tools" => {
                    flags.tools = Some(if value.trim().eq_ignore_ascii_case("none") {
                        Vec::new()
                    } else {
                        parse_names(&value)
                    });
                }
                "--extras" => flags.extras = Some(parse_list(&value)),
                "--multiboot-mode" => flags.multiboot_mode = Some(value),
                "--multiboot-sources" => flags.multiboot_sources = Some(parse_names(&value)),
                _ => unreachable!("takes_value lists every flag"),
            }
            flags.any = true;
        } else if arg.starts_with("--") {
            return Err(format!("unknown flag: {arg}"));
        } else if flags.out.is_some() {
            return Err(format!("unexpected argument: {arg}"));
        } else {
            flags.out = Some(arg.to_string());
        }
    }

    Ok(flags)
}

pub fn cmd_wizard(args: &[String]) -> ExitCode {
    let flags = match parse_flags(args) {
        Ok(flags) => flags,
        Err(message) => return usage_error(&message),
    };

    let config = match load_config() {
        Ok(config) => config,
        Err(code) => return code,
    };

    let preset_ids: Vec<&str> = config.presets.iter().map(|preset| preset.id.as_str()).collect();
    let default_preset = core::wizard::default_preset(&config);

    let kind;
    let image;
    let index;
    let preset;
    let keep;
    let debloat;
    let rust;
    let extras;
    let out;
    let mut profile = flags.profile.clone();
    let mut target_os = flags.target_os.clone();
    let mut tier_override: Option<core::plan::DeepTier> = match &flags.tier {
        Some(raw) => match core::plan::DeepTier::parse(&raw.to_uppercase()) {
            Some(t) => Some(t),
            None => return exit_with(EXIT_INPUT, format!("unknown deep tier: {raw}")),
        },
        None => None,
    };
    let mut deep_items = flags.deep.clone();
    let mut tweaks = flags.tweaks.clone();
    let rust_tools = flags.tools.clone();
    let multiboot = match (&flags.multiboot_mode, &flags.multiboot_sources) {
        (Some(mode), sources) => Some(core::plan::MultibootPlan {
            mode: mode.clone(),
            sources: sources.clone().unwrap_or_default(),
        }),
        (None, Some(sources)) => Some(core::plan::MultibootPlan {
            mode: "separate".to_string(),
            sources: sources.clone(),
        }),
        (None, None) => None,
    };

    if flags.any {
        // Flags only: no prompts. Missing values take their defaults.
        kind = flags.kind.unwrap_or_else(|| "iso".to_string());
        let Some(path) = flags.image else {
            return usage_error("--image <path> is required when flags are used");
        };
        image = path;
        index = match index_for(&kind, &flags.index.unwrap_or_default()) {
            Ok(index) => index,
            Err(message) => return exit_with(EXIT_INPUT, message),
        };
        preset = flags.preset.unwrap_or_else(|| default_preset.clone());
        keep = flags.keep.unwrap_or_default();
        debloat = flags.debloat.unwrap_or_default();
        rust = flags.rust;
        extras = flags.extras.unwrap_or_default();
        out = flags.out.unwrap_or_else(|| "plan.json".to_string());
    } else {
        println!(
            "{}: wizard (config in {})",
            core::tool_name(),
            config.root.display()
        );
        println!("The answers make a plan. Nothing changes on this machine.");
        println!("Presets:");
        for preset in &config.presets {
            println!(
                "  {:<13}{:<9}{:<4}{:<9}{}",
                preset.id, preset.profile, preset.deep_tier, preset.safety, preset.name
            );
        }

        kind = match ask_choice(
            "Target kind (iso, wim, esd) [iso]: ",
            &core::wizard::TARGET_KINDS,
            "iso",
        ) {
            Some(value) => value,
            None => return input_ended(),
        };

        image = loop {
            match ask("Image path: ") {
                Some(answer) if answer.is_empty() => eprintln!("  the image path is required"),
                Some(answer) => break answer,
                None => return input_ended(),
            }
        };

        let raw = if kind == "iso" {
            String::new()
        } else {
            match ask("Image index [1]: ") {
                Some(value) => value,
                None => return input_ended(),
            }
        };
        index = match index_for(&kind, &raw) {
            Ok(index) => index,
            Err(message) => return exit_with(EXIT_INPUT, message),
        };

        preset = match ask_choice(
            &format!("Preset [{default_preset}]: "),
            &preset_ids,
            &default_preset,
        ) {
            Some(value) => value,
            None => return input_ended(),
        };
        let Some(chosen) = config.presets.iter().find(|known| known.id == preset) else {
            return exit_with(
                EXIT_INPUT,
                format!("preset not in the config tree: {preset}"),
            );
        };

        if preset == "custom" {
            let chosen_os = match ask_choice(
                "Target Windows OS (auto, win10, win11) [auto]: ",
                &core::wizard::TARGET_OS_LIST,
                "auto",
            ) {
                Some(v) => v,
                None => return input_ended(),
            };
            target_os = Some(chosen_os);

            let chosen_prof = match ask_choice(
                "Custom base profile (lean, extreme) [lean]: ",
                &["lean", "extreme"],
                "lean",
            ) {
                Some(v) => v,
                None => return input_ended(),
            };
            profile = Some(chosen_prof);

            let chosen_tier = match ask_choice(
                "Custom deep tier (T0, T1, T2, T3, T4) [T2]: ",
                &["T0", "T1", "T2", "T3", "T4"],
                "T2",
            ) {
                Some(v) => v,
                None => return input_ended(),
            };
            tier_override = core::plan::DeepTier::parse(&chosen_tier);

            if let Some(answer) = ask("Custom deep item ids, comma list [tier defaults]: ") {
                let parsed = parse_list(&answer);
                if !parsed.is_empty() {
                    deep_items = Some(parsed);
                }
            } else {
                return input_ended();
            }

            if let Some(answer) = ask("Custom registry tweak ids or 'none' [profile defaults]: ") {
                if answer.eq_ignore_ascii_case("none") {
                    tweaks = Some(Vec::new());
                } else {
                    let parsed = parse_names(&answer);
                    if !parsed.is_empty() {
                        tweaks = Some(parsed);
                    }
                }
            } else {
                return input_ended();
            }
        }

        println!("  the preset keeps: {}", chosen.keep.join(", "));
        keep = match ask("Extra keep tags, comma list [none]: ") {
            Some(answer) => parse_list(&answer),
            None => return input_ended(),
        };

        let lists = config.debloat.lists();
        let group_list: Vec<String> = core::wizard::DEBLOAT_GROUPS
            .iter()
            .map(|(group, list_name)| {
                let count = lists
                    .iter()
                    .find(|(name, _)| name == list_name)
                    .map(|(_, items)| items.len())
                    .unwrap_or(0);
                format!("{group}: {count}")
            })
            .collect();
        debloat = match ask(&format!(
            "Debloat groups or item ids, comma list [none] ({}): ",
            group_list.join(", ")
        )) {
            Some(answer) => parse_names(&answer),
            None => return input_ended(),
        };

        let preset_rust = match chosen.rust_profile.as_str() {
            "" => "none",
            other => other,
        };
        rust = match ask_choice(
            &format!("Rust profile (none, cli, all) [{preset_rust}]: "),
            &core::wizard::RUST_PROFILES,
            preset_rust,
        ) {
            Some(value) => Some(value),
            None => return input_ended(),
        };

        let boot_ids: Vec<&str> = config
            .boot_extras
            .iter()
            .map(|extra| extra.id.as_str())
            .collect();
        extras = match ask(&format!(
            "Boot extras, comma list or Enter for none ({}): ",
            boot_ids.join(", ")
        )) {
            Some(answer) => parse_list(&answer),
            None => return input_ended(),
        };

        out = flags.out.unwrap_or_else(|| "plan.json".to_string());
    }

    let choices = core::wizard::WizardChoices {
        kind,
        path: image,
        index,
        preset,
        keep,
        rust,
        boot_extras: extras,
        debloat,
        profile,
        reset_base: flags.reset_base,
        tier: tier_override,
        deep_items,
        tweaks,
        rust_tools,
        multiboot,
        target_os,
    };
    let plan = match core::wizard::build_plan(&choices, &config) {
        Ok(plan) => plan,
        Err(error) => return exit_with(EXIT_INPUT, error),
    };

    println!("Plan summary:");
    print_plan_summary(&plan);

    let result = core::plan::validate(&plan).and_then(|()| core::plan::validate_ids(&plan, &config));
    if let Err(error) = result {
        return exit_with(
            plan_error_code(&error),
            format!("{error}; no plan written"),
        );
    }

    if let Err(error) = core::plan::write_plan(&plan, &out) {
        return exit_with(EXIT_FAILURE, error);
    }

    println!("Plan written: {out}");
    println!("Next: hybridkit-cli plan {out}");
    ExitCode::SUCCESS
}
