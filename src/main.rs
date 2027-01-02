#![forbid(unsafe_code)]

//! sigmaos-team — team interface CLI.
//!
//!   create NAME --runner R [--watch W]     create team (ports start down)
//!   add NAME PORT [--priority N]           add port to team
//!   remove NAME PORT                      remove port
//!   link NAME PORT up|down                set port link state
//!   priority NAME PORT N                  set port priority
//!   runner NAME R                         change runner
//!   watch NAME W                          change link-watch policy
//!   tx NAME [--key N] [--n N]             simulate TX picks
//!   list [--json]                         show all teams
//!   show NAME [--json]                    show one team
//!
//! Runners: roundrobin|activebackup|broadcast|lacp|loadbalance
//! Watches: passive|ethtool|arp|nsna
//! State: --state PATH (default XDG state dir).

use sigmaos_team_lib::store::{default_state_path, load, save};
use sigmaos_team_lib::team::{Link, LinkWatch, Runner, Team};
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
sigmaos-team — team interface (bonding) model

USAGE:
    sigmaos-team <command> [--state PATH] [--json]

COMMANDS:
    create NAME --runner R [--watch W]
    add NAME PORT [--priority N]
    remove NAME PORT
    link NAME PORT up|down
    priority NAME PORT N
    runner NAME R
    watch NAME W
    tx NAME [--key N] [--n N]
    list | show NAME

State persists to --state PATH (default
$XDG_STATE_HOME/sigmaos-team/teams.json).";

fn main() -> ExitCode {
    let argv: Vec<String> = env::args().skip(1).collect();
    let cmd = argv.first().map(String::as_str).unwrap_or("");
    let args = &argv[1.min(argv.len())..];
    match cmd {
        "create" => cmd_create(args),
        "add" => cmd_add(args),
        "remove" => cmd_remove(args),
        "link" => cmd_link(args),
        "priority" => cmd_priority(args),
        "runner" => cmd_runner(args),
        "watch" => cmd_watch(args),
        "tx" => cmd_tx(args),
        "list" => cmd_list(args),
        "show" => cmd_show(args),
        "-h" | "--help" | "help" | "" => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("unknown command: {other}\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

// ---------- arg helpers ----------

fn opt(args: &[String], key: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == key).map(|w| w[1].clone())
}

fn has(args: &[String], key: &str) -> bool {
    args.iter().any(|a| a == key)
}

const VALUE_FLAGS: &[&str] = &[
    "--state",
    "--runner",
    "--watch",
    "--priority",
    "--key",
    "--n",
];

fn positional(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a.starts_with("--") {
            i += if VALUE_FLAGS.contains(&a.as_str()) {
                2
            } else {
                1
            };
            continue;
        }
        out.push(a.clone());
        i += 1;
    }
    out
}

fn state_path(args: &[String]) -> PathBuf {
    opt(args, "--state")
        .map(PathBuf::from)
        .unwrap_or_else(default_state_path)
}

fn load_teams(args: &[String]) -> Result<Vec<Team>, String> {
    load(&state_path(args)).map_err(|e| e.to_string())
}

fn save_teams(args: &[String], teams: &[Team]) -> Result<(), String> {
    save(&state_path(args), teams).map_err(|e| e.to_string())
}

fn fail(msg: &str) -> ExitCode {
    eprintln!("error: {msg}");
    ExitCode::from(2)
}

fn find_team<'a>(teams: &'a mut [Team], name: &str) -> Result<&'a mut Team, String> {
    teams
        .iter_mut()
        .find(|t| t.name == name)
        .ok_or_else(|| format!("unknown team: {name}"))
}

fn parse_runner(s: &str) -> Result<Runner, String> {
    Runner::parse(s).ok_or_else(|| format!("unknown runner: {s}"))
}

fn parse_watch(s: &str) -> Result<LinkWatch, String> {
    match s {
        "passive" => Ok(LinkWatch::Passive),
        "ethtool" => Ok(LinkWatch::Ethtool),
        "arp" => Ok(LinkWatch::Arp),
        "nsna" | "nsnaping" => Ok(LinkWatch::NsnaPing),
        other => Err(format!("unknown watch: {other}")),
    }
}

// ---------- commands ----------

fn cmd_create(args: &[String]) -> ExitCode {
    let pos = positional(args);
    if pos.len() != 1 {
        return fail("usage: create NAME --runner R [--watch W]");
    }
    let runner = match opt(args, "--runner").as_deref().map(parse_runner) {
        Some(Ok(r)) => r,
        Some(Err(e)) => return fail(&e),
        None => return fail("create requires --runner R"),
    };
    let watch = match opt(args, "--watch") {
        Some(w) => match parse_watch(&w) {
            Ok(v) => v,
            Err(e) => return fail(&e),
        },
        None => LinkWatch::Passive,
    };
    let mut teams = match load_teams(args) {
        Ok(t) => t,
        Err(e) => return fail(&e),
    };
    if teams.iter().any(|t| t.name == pos[0]) {
        return fail(&format!("team already exists: {}", pos[0]));
    }
    let t = Team::new(&pos[0], runner, watch);
    teams.push(t);
    if let Err(e) = save_teams(args, &teams) {
        return fail(&e);
    }
    println!(
        "created {} runner={} watch={:?}",
        pos[0],
        runner.name(),
        watch
    );
    ExitCode::SUCCESS
}

fn cmd_add(args: &[String]) -> ExitCode {
    let pos = positional(args);
    if pos.len() != 2 {
        return fail("usage: add NAME PORT [--priority N]");
    }
    let mut teams = match load_teams(args) {
        Ok(t) => t,
        Err(e) => return fail(&e),
    };
    let pri = opt(args, "--priority")
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or(0);
    let t = match find_team(&mut teams, &pos[0]) {
        Ok(t) => t,
        Err(e) => return fail(&e),
    };
    if let Err(e) = t.add_port(&pos[1]) {
        return fail(&e.to_string());
    }
    let _ = t.set_priority(&pos[1], pri);
    if let Err(e) = save_teams(args, &teams) {
        return fail(&e);
    }
    println!("added {} to {} (priority {pri})", pos[1], pos[0]);
    ExitCode::SUCCESS
}

fn cmd_remove(args: &[String]) -> ExitCode {
    let pos = positional(args);
    if pos.len() != 2 {
        return fail("usage: remove NAME PORT");
    }
    let mut teams = match load_teams(args) {
        Ok(t) => t,
        Err(e) => return fail(&e),
    };
    let t = match find_team(&mut teams, &pos[0]) {
        Ok(t) => t,
        Err(e) => return fail(&e),
    };
    match t.remove_port(&pos[1]) {
        Ok(p) => {
            let _ = save_teams(args, &teams);
            println!("removed {} from {}", p.name, pos[0]);
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e.to_string()),
    }
}

fn cmd_link(args: &[String]) -> ExitCode {
    let pos = positional(args);
    if pos.len() != 3 || (pos[2] != "up" && pos[2] != "down") {
        return fail("usage: link NAME PORT up|down");
    }
    let mut teams = match load_teams(args) {
        Ok(t) => t,
        Err(e) => return fail(&e),
    };
    let t = match find_team(&mut teams, &pos[0]) {
        Ok(t) => t,
        Err(e) => return fail(&e),
    };
    let link = if pos[2] == "up" { Link::Up } else { Link::Down };
    match t.set_link(&pos[1], link) {
        Ok(()) => {
            let _ = save_teams(args, &teams);
            println!("{} {} → {:?}", pos[1], pos[0], link);
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e.to_string()),
    }
}

fn cmd_priority(args: &[String]) -> ExitCode {
    let pos = positional(args);
    if pos.len() != 3 {
        return fail("usage: priority NAME PORT N");
    }
    let pri: i32 = match pos[2].parse() {
        Ok(v) => v,
        Err(_) => return fail("priority must be an integer"),
    };
    let mut teams = match load_teams(args) {
        Ok(t) => t,
        Err(e) => return fail(&e),
    };
    let t = match find_team(&mut teams, &pos[0]) {
        Ok(t) => t,
        Err(e) => return fail(&e),
    };
    match t.set_priority(&pos[1], pri) {
        Ok(()) => {
            let _ = save_teams(args, &teams);
            println!("{} priority={pri}", pos[1]);
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e.to_string()),
    }
}

fn cmd_runner(args: &[String]) -> ExitCode {
    let pos = positional(args);
    if pos.len() != 2 {
        return fail("usage: runner NAME R");
    }
    let runner = match parse_runner(&pos[1]) {
        Ok(r) => r,
        Err(e) => return fail(&e),
    };
    let mut teams = match load_teams(args) {
        Ok(t) => t,
        Err(e) => return fail(&e),
    };
    let t = match find_team(&mut teams, &pos[0]) {
        Ok(t) => t,
        Err(e) => return fail(&e),
    };
    t.runner = runner;
    let _ = save_teams(args, &teams);
    println!("{} runner={}", pos[0], runner.name());
    ExitCode::SUCCESS
}

fn cmd_watch(args: &[String]) -> ExitCode {
    let pos = positional(args);
    if pos.len() != 2 {
        return fail("usage: watch NAME W");
    }
    let watch = match parse_watch(&pos[1]) {
        Ok(w) => w,
        Err(e) => return fail(&e),
    };
    let mut teams = match load_teams(args) {
        Ok(t) => t,
        Err(e) => return fail(&e),
    };
    let t = match find_team(&mut teams, &pos[0]) {
        Ok(t) => t,
        Err(e) => return fail(&e),
    };
    t.link_watch = watch;
    let _ = save_teams(args, &teams);
    println!("{} watch={watch:?}", pos[0]);
    ExitCode::SUCCESS
}

fn cmd_tx(args: &[String]) -> ExitCode {
    let pos = positional(args);
    if pos.len() != 1 {
        return fail("usage: tx NAME [--key N] [--n N]");
    }
    let key: u64 = opt(args, "--key").and_then(|v| v.parse().ok()).unwrap_or(0);
    let n: usize = opt(args, "--n").and_then(|v| v.parse().ok()).unwrap_or(1);
    let mut teams = match load_teams(args) {
        Ok(t) => t,
        Err(e) => return fail(&e),
    };
    let t = match find_team(&mut teams, &pos[0]) {
        Ok(t) => t,
        Err(e) => return fail(&e),
    };
    let mut picks = Vec::new();
    for _ in 0..n {
        match t.tx(key) {
            Ok(name) => picks.push(name),
            Err(e) => return fail(&e.to_string()),
        }
    }
    if has(args, "--json") {
        println!(
            "{}",
            serde_json::json!({"team": pos[0], "runner": t.runner.name(), "picks": picks})
        );
        return ExitCode::SUCCESS;
    }
    for p in picks {
        println!("{p}");
    }
    ExitCode::SUCCESS
}

fn cmd_list(args: &[String]) -> ExitCode {
    let teams = match load_teams(args) {
        Ok(t) => t,
        Err(e) => return fail(&e),
    };
    if has(args, "--json") {
        match serde_json::to_string_pretty(&teams) {
            Ok(j) => println!("{j}"),
            Err(e) => return fail(&e.to_string()),
        }
        return ExitCode::SUCCESS;
    }
    if teams.is_empty() {
        println!("no teams (create with 'create NAME --runner R')");
        return ExitCode::SUCCESS;
    }
    for t in &teams {
        let up = t.up_ports().join(",");
        println!(
            "{:<12} runner={:<13} watch={:<8} ports={} up=[{}]",
            t.name,
            t.runner.name(),
            format!("{:?}", t.link_watch),
            t.ports.len(),
            up
        );
    }
    ExitCode::SUCCESS
}

fn cmd_show(args: &[String]) -> ExitCode {
    let pos = positional(args);
    if pos.len() != 1 {
        return fail("usage: show NAME [--json]");
    }
    let teams = match load_teams(args) {
        Ok(t) => t,
        Err(e) => return fail(&e),
    };
    let t = match teams.iter().find(|t| t.name == pos[0]) {
        Some(t) => t,
        None => return fail(&format!("unknown team: {}", pos[0])),
    };
    if has(args, "--json") {
        match serde_json::to_string_pretty(t) {
            Ok(j) => println!("{j}"),
            Err(e) => return fail(&e.to_string()),
        }
        return ExitCode::SUCCESS;
    }
    println!(
        "team {} runner={} watch={:?}",
        t.name,
        t.runner.name(),
        t.link_watch
    );
    for p in &t.ports {
        println!(
            "  {:<12} link={:?} priority={} txq={} rxq={}",
            p.name, p.link, p.priority, p.tx_queue, p.rx_queue
        );
    }
    ExitCode::SUCCESS
}
