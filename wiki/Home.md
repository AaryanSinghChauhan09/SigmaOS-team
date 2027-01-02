# SigmaOS-team

Linux team driver model: aggregated ports, TX runners (roundrobin/activebackup/broadcast/lacp/loadbalance), link-watch failover

**Status:** Beta · stability `beta` · rust · GPL-3.0-or-later

## Component Contract

- **Provides:** `team-model`, `link-aggregation`, `failover`
- **Depends on:** none declared
- **Test evidence:** `10 tests green; CLI e2e verified (priority failover, lacp flow stability, JSON persistence)`
- **Next milestone:** netlink device creation, LACPDU state machine, probe backends, stats export

## Modules

- `store`
- `team`

## Overview

Linux team-driver model for SigmaOS — network interface aggregation
with pluggable TX runners, port link state, and link-watch policies.

- **Category:** Network
- **Engine:** team
- **Tier:** 2
- **Language:** Rust
- **Provides:** team model, runners, link-watch

## What it does

- **Team/Port model** — a team interface owns up to 16 ports with
  link state, priority, and TX/RX queue counters.
- **Runners (TX selection)** — `roundrobin` (per-packet over up
  ports), `activebackup` (highest-priority up port, automatic
  failover), `broadcast` (fan-out to all up ports), `lacp`
  (802.3ad-style consistent hash of a flow key), `loadbalance`
  (shortest TX queue).
- **Link-watch policies** — `passive`/`ethtool`/`arp`/`nsna` recorded
  per team; `apply_watch` ingests probe results and reports state
  changes.
- **Persistence** — atomic JSON under the XDG state dir.

## CLI

```sh
sigmaos-team create team0 --runner activebackup --watch ethtool
sigmaos-team add team0 eth0 --priority 5
sigmaos-team add team0 eth1 --priority 10
sigmaos-team link team0 eth0 up
sigmaos-team link team0 eth1 up
sigmaos-team tx team0 --n 4          # all picks → eth1 (priority)
sigmaos-team link team0 eth1 down
sigmaos-team tx team0                # fails over → eth0
sigmaos-team runner team0 lacp
sigmaos-team tx team0 --key 42 --n 4 # flow-stable picks
sigmaos-team list --json
```

All commands accept `--state PATH`; `list`/`show`/`tx` accept `--json`.

## Library

```rust
use sigmaos_team_lib::{Team, Runner, LinkWatch, Link};

let mut t = Team::new("team0", Runner::ActiveBackup, LinkWatch::Ethtool);
t.add_port("eth0")?;
t.set_link("eth0", Link::Up)?;
let port = t.tx(flow_key)?;          // selected port name
```

## Honest limits

- Control-plane model only — no netlink, no actual interface
  creation, no LACPDU exchange. Callers feed link states from their
  own probe backends (`ethtool`/`arp`/`NSNAping` equivalents).
- `lacp` hashing is a software consistent-hash, not a full 802.3ad
  state machine (no partner sync, marker protocol, or collector
  distribution).
- Broadcast returns the selection port; fan-out is the caller's job.

## Build & Test

```sh
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

Part of the [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS)
multi-repository component ecosystem.

## License

GPL-3.0-or-later — see [LICENSE](../LICENSE).

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector & registry
- [SigmaOS-meta](https://github.com/AaryanSinghChauhan09/SigmaOS-meta) — fleet status & agent guide
- [SigmaOS-ISO](https://github.com/AaryanSinghChauhan09/SigmaOS-ISO) — bootable images + installers

## Links

- [Repository](https://github.com/AaryanSinghChauhan09/SigmaOS-team)
- [README](../README.md) · [AGENTS](../AGENTS.md) · [COMPONENT.toml](../COMPONENT.toml)
- [SigmaOS Fleet Registry](https://github.com/AaryanSinghChauhan09/SigmaOS)
- [SigmaOS Documentation](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki)
