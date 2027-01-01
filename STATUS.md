# SigmaOS-team — Status

> **Last Inspected:** 2026-12-25 | **Component ID:** `sigmaos-team` | **License:** `GPL-3.0-or-later`

## 1. Current Working Status

- **Description:** Linux team driver model — aggregated ports, TX runner selection, link-watch failover policies
- **Working State**: Working — CLI verified end-to-end
- **Declared Maturity**: Beta
- **Test Evidence**: 10 tests green (port add/remove/dup/unknown, RR cycling over up-ports only, activebackup priority + failover chain + NoCarrier, lacp flow-stability + distribution, loadbalance shortest-queue, apply_watch change reporting, runner parse, broadcast up-port selection, store roundtrip/missing); e2e: create→add×3→link up→activebackup picks pri-10 port→link down→failover→switch lacp→flow-stable picks→`list --json` round-trip.
- **Next Milestone**: real netlink team device creation, LACPDU state machine, NSNAping/arp probe backends, per-port stats export
- **CI Workflows**: scaffold workflows present; candidate for `cargo test` matrix
- **Git State**: Local commit; GitHub repo creation pending (rate limit)

## 2. What's implemented

`team` (Team/Port/Runner/LinkWatch model; tx_port selection for roundrobin/activebackup/broadcast/lacp/loadbalance; apply_watch batch link updates; tx/rx queue accounting) · `store` (atomic JSON teams file) · CLI `create`/`add`/`remove`/`link`/`priority`/`runner`/`watch`/`tx`/`list`/`show` with `--state`/`--json`.

## 3. Architecture

Two modules behind one lib; runner selection is pure functions over port state — no I/O in the lib, no unsafe. Link-watch is a recorded policy + `apply_watch` ingestion point, keeping probe mechanisms caller-side.

## 4. Honest limits & scope split

No netlink/device creation, no real LACPDU exchange (lacp = consistent-hash only), no probe backends yet. Distinct from `SigmaOS-network-config` (netplan-style declarative config) and `SigmaOS-load-balancer` (L4 upstream pools) — this owns the kernel team/bonding driver model.

<!-- sigmaos-whats-next:begin -->

## What's next

- **Declared maturity:** `Beta`
- **Next milestone:** netlink device creation, LACPDU state machine, probe backends, stats export
- **Test evidence:** 10 tests green; CLI e2e verified (priority failover, lacp flow stability, JSON persistence)
- Declared next milestone: netlink device creation, LACPDU state machine, probe backends, stats export
- Harden edge cases, extend differential tests against the reference behavior, and wire the component into the ISO image / dependent suites.
- Agent entry points: `AGENTS.md` (rules), `STATUS.md` (current state + fleet connections), `COMPONENT.toml` (contract), `wiki/` (full docs).

<!-- sigmaos-whats-next:end -->
