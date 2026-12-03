mod awake;
mod cli;
mod commands;
mod config;
mod config_migrate;
mod data;
mod deewlog;
mod encode;
mod error;
mod events;
mod get_tools;
mod harletty;
mod help;
mod info;
mod inputs;
mod interrupt;
mod live;
mod markup;
mod master;
mod output_name;
mod pipe;
mod pipeline;
mod plan;
mod probe;
mod probe_json;
mod prompt;
mod summary;
mod term;
mod toml_highlight;
mod tools;
mod ui;
mod update;
mod util;

/// Exit quietly (like a process killed by SIGPIPE) when stdout is closed,
/// e.g. `deew -cl | head`, instead of printing a panic message.
fn exit_quietly_on_broken_pipe() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if info.to_string().contains("Broken pipe") {
            std::process::exit(141);
        }
        default_hook(info);
    }));
}

fn main() {
    exit_quietly_on_broken_pipe();
    update::cleanup_leftovers();
    events::init();
    interrupt::install();
    let argv: Vec<String> = std::env::args().skip(1).collect();

    if argv.is_empty() {
        cli::print_help(false);
        std::process::exit(1);
    }

    if argv.iter().any(|a| a == "--probe-json") {
        probe_json::run(&argv, &config::Paths::resolve());
    }

    let args = cli::parse(&argv);

    if args.changelog {
        info::print_changelog();
    }
    let paths = config::Paths::resolve();

    if args.list_bitrates {
        info::list_bitrates(&paths);
    }
    if args.print_logos {
        info::print_logos();
    }

    if args.update {
        update::run(&paths.exe_dir, args.update_all, args.no_prompt);
    }

    if args.get_tools {
        get_tools::run(&paths.exe_dir);
    }

    if args.config {
        config::show_config(&paths);
    }
    if args.migrate_config {
        config::migrate_command(&paths);
    }
    if args.generate_config {
        config::generate_config_asking(&paths, args.no_prompt);
    }

    let config = config::load(&paths);

    if args.input.as_ref().is_none_or(|input| input.is_empty()) {
        cli::usage_error("the following arguments are required: -i/--input");
    }

    pipeline::run(args, config, paths);
}
