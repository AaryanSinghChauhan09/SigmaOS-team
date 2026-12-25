//! Team device model — aggregated ports with runner-based TX selection.
//!
//! Models the Linux `team` driver's control plane: a team interface
//! owns ports (slaves) in link up/down state, a runner (mode) decides
//! which port transmits each packet/flow, and a link-watch policy
//! decides how port state is refreshed. This crate is mechanism only —
//! it never opens sockets or touches netlink; callers feed it link
//! states (from ethtool/arp/NSNAping probes or tests) and consume TX
//! port decisions.

use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// Errors operating on a team.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TeamError {
    /// Duplicate port name.
    #[error("duplicate port: {0}")]
    DuplicatePort(String),
    /// No such port.
    #[error("unknown port: {0}")]
    UnknownPort(String),
    /// Port limit reached.
    #[error("port limit {0} reached")]
    PortLimit(usize),
    /// No port is currently link-up.
    #[error("no link-up ports")]
    NoCarrier,
}

/// Result alias for team operations.
pub type TeamResult<T> = Result<T, TeamError>;

/// Link state of a port.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Link {
    /// Carrier present — eligible for TX/RX.
    Up,
    /// No carrier — excluded from selection.
    Down,
}

/// Link-watch policy: how port link state is refreshed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkWatch {
    /// No active monitoring; state set externally only.
    Passive,
    /// ethtool-style carrier check.
    Ethtool,
    /// ARP-based probing.
    Arp,
    /// IPv6 neighbour-solicitation probing.
    NsnaPing,
}

/// Runner (team mode) — decides TX port selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Runner {
    /// Transmit round-robin over link-up ports (per-packet).
    RoundRobin,
    /// All traffic on the highest-priority link-up port (failover).
    ActiveBackup,
    /// Transmit on every link-up port (for sniffing/duplication).
    Broadcast,
    /// 802.3ad-style: consistent-hash a flow key onto link-up ports.
    Lacp,
    /// TX to the link-up port with the smallest TX queue.
    LoadBalance,
}

impl Runner {
    /// Parse a runner name.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "roundrobin" | "rr" => Some(Self::RoundRobin),
            "activebackup" | "ab" => Some(Self::ActiveBackup),
            "broadcast" | "bc" => Some(Self::Broadcast),
            "lacp" => Some(Self::Lacp),
            "loadbalance" | "lb" => Some(Self::LoadBalance),
            _ => None,
        }
    }

    /// Canonical name.
    pub fn name(self) -> &'static str {
        match self {
            Self::RoundRobin => "roundrobin",
            Self::ActiveBackup => "activebackup",
            Self::Broadcast => "broadcast",
            Self::Lacp => "lacp",
            Self::LoadBalance => "loadbalance",
        }
    }
}

/// A port (slave) of a team.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Port {
    /// Interface name (e.g. "eth0").
    pub name: String,
    /// Current link state.
    pub link: Link,
    /// Priority — higher wins in activebackup (default 0).
    #[serde(default)]
    pub priority: i32,
    /// TX queue depth (for loadbalance).
    #[serde(default)]
    pub tx_queue: u64,
    /// RX queue depth (stats).
    #[serde(default)]
    pub rx_queue: u64,
}

/// A team interface.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Team {
    /// Team interface name (e.g. "team0").
    pub name: String,
    /// TX runner.
    pub runner: Runner,
    /// Link-watch policy.
    pub link_watch: LinkWatch,
    /// Ports in add order.
    pub ports: Vec<Port>,
    /// Round-robin cursor (transient; reset-safe via serde default).
    #[serde(skip)]
    rr_cursor: usize,
}

impl Team {
    /// Create a team.
    pub fn new(name: impl Into<String>, runner: Runner, link_watch: LinkWatch) -> Self {
        Self {
            name: name.into(),
            runner,
            link_watch,
            ports: Vec::new(),
            rr_cursor: 0,
        }
    }

    /// Maximum ports (matches typical kernel team limits).
    pub const MAX_PORTS: usize = 16;

    /// Add a port (starts link-down until first watch update).
    pub fn add_port(&mut self, name: impl Into<String>) -> TeamResult<()> {
        let name = name.into();
        if self.ports.iter().any(|p| p.name == name) {
            return Err(TeamError::DuplicatePort(name));
        }
        if self.ports.len() >= Self::MAX_PORTS {
            return Err(TeamError::PortLimit(Self::MAX_PORTS));
        }
        self.ports.push(Port {
            name,
            link: Link::Down,
            priority: 0,
            tx_queue: 0,
            rx_queue: 0,
        });
        Ok(())
    }

    /// Remove a port.
    pub fn remove_port(&mut self, name: &str) -> TeamResult<Port> {
        let i = self
            .ports
            .iter()
            .position(|p| p.name == name)
            .ok_or_else(|| TeamError::UnknownPort(name.to_string()))?;
        Ok(self.ports.remove(i))
    }

    /// Set link state (as reported by the link-watch mechanism).
    pub fn set_link(&mut self, name: &str, link: Link) -> TeamResult<()> {
        let p = self
            .ports
            .iter_mut()
            .find(|p| p.name == name)
            .ok_or_else(|| TeamError::UnknownPort(name.to_string()))?;
        p.link = link;
        Ok(())
    }

    /// Set port priority.
    pub fn set_priority(&mut self, name: &str, priority: i32) -> TeamResult<()> {
        let p = self
            .ports
            .iter_mut()
            .find(|p| p.name == name)
            .ok_or_else(|| TeamError::UnknownPort(name.to_string()))?;
        p.priority = priority;
        Ok(())
    }

    /// Indices of link-up ports.
    pub fn up_indices(&self) -> Vec<usize> {
        self.ports
            .iter()
            .enumerate()
            .filter(|(_, p)| p.link == Link::Up)
            .map(|(i, _)| i)
            .collect()
    }

    /// Link-up port names.
    pub fn up_ports(&self) -> Vec<&str> {
        self.up_indices()
            .into_iter()
            .map(|i| self.ports[i].name.as_str())
            .collect()
    }

    /// Select the TX port for a flow. `flow_key` is hashed for lacp;
    /// ignored by other runners. Returns port index.
    pub fn tx_port(&mut self, flow_key: u64) -> TeamResult<usize> {
        let up = self.up_indices();
        if up.is_empty() {
            return Err(TeamError::NoCarrier);
        }
        match self.runner {
            Runner::RoundRobin => {
                let i = up[self.rr_cursor % up.len()];
                self.rr_cursor = self.rr_cursor.wrapping_add(1);
                Ok(i)
            }
            Runner::ActiveBackup => {
                // Highest priority, ties → lowest index (stable).
                let mut best = up[0];
                for &i in &up[1..] {
                    if self.ports[i].priority > self.ports[best].priority {
                        best = i;
                    }
                }
                Ok(best)
            }
            Runner::Broadcast => Ok(up[0]), // caller iterates up_ports for fan-out
            Runner::Lacp => {
                let mut h = DefaultHasher::new();
                flow_key.hash(&mut h);
                Ok(up[(h.finish() as usize) % up.len()])
            }
            Runner::LoadBalance => {
                let mut best = up[0];
                for &i in &up[1..] {
                    if self.ports[i].tx_queue < self.ports[best].tx_queue {
                        best = i;
                    }
                }
                Ok(best)
            }
        }
    }

    /// Record a TX on the selected port (bumps its queue for
    /// loadbalance accounting).
    pub fn tx(&mut self, flow_key: u64) -> TeamResult<String> {
        let i = self.tx_port(flow_key)?;
        self.ports[i].tx_queue += 1;
        Ok(self.ports[i].name.clone())
    }

    /// Record completed TX/RX on a port (decrement queue).
    pub fn tx_complete(&mut self, name: &str) {
        if let Some(p) = self.ports.iter_mut().find(|p| p.name == name) {
            p.tx_queue = p.tx_queue.saturating_sub(1);
        }
    }

    /// Record an RX on a port.
    pub fn rx(&mut self, name: &str) {
        if let Some(p) = self.ports.iter_mut().find(|p| p.name == name) {
            p.rx_queue += 1;
        }
    }

    /// Apply a link-watch result batch: `(port_name, up)` pairs.
    /// Returns names whose state changed.
    pub fn apply_watch(&mut self, results: &[(String, bool)]) -> Vec<String> {
        let mut changed = Vec::new();
        for (name, up) in results {
            let want = if *up { Link::Up } else { Link::Down };
            if let Some(p) = self.ports.iter_mut().find(|p| p.name == *name) {
                if p.link != want {
                    p.link = want;
                    changed.push(name.clone());
                }
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn team_with_ports(runner: Runner, ports: &[(&str, i32)]) -> Team {
        let mut t = Team::new("team0", runner, LinkWatch::Passive);
        for (n, pri) in ports {
            t.add_port(*n).unwrap();
            t.set_priority(n, *pri).unwrap();
            t.set_link(n, Link::Up).unwrap();
        }
        t
    }

    #[test]
    fn add_remove_port() {
        let mut t = Team::new("t", Runner::RoundRobin, LinkWatch::Passive);
        t.add_port("eth0").unwrap();
        assert!(matches!(
            t.add_port("eth0"),
            Err(TeamError::DuplicatePort(_))
        ));
        assert!(t.add_port("eth1").is_ok());
        t.remove_port("eth0").unwrap();
        assert!(matches!(
            t.remove_port("zz"),
            Err(TeamError::UnknownPort(_))
        ));
    }

    #[test]
    fn roundrobin_cycles_up_ports() {
        let mut t = team_with_ports(Runner::RoundRobin, &[("a", 0), ("b", 0), ("c", 0)]);
        t.set_link("b", Link::Down).unwrap();
        let seq: Vec<_> = (0..4).map(|_| t.tx(0).unwrap()).collect();
        assert_eq!(seq, vec!["a", "c", "a", "c"]);
    }

    #[test]
    fn activebackup_failover() {
        let mut t = team_with_ports(Runner::ActiveBackup, &[("a", 0), ("b", 10), ("c", 5)]);
        assert_eq!(t.tx(0).unwrap(), "b"); // highest priority
        t.set_link("b", Link::Down).unwrap();
        assert_eq!(t.tx(0).unwrap(), "c"); // failover to next priority
        t.set_link("c", Link::Down).unwrap();
        assert_eq!(t.tx(0).unwrap(), "a");
        t.set_link("a", Link::Down).unwrap();
        assert!(matches!(t.tx(0), Err(TeamError::NoCarrier)));
    }

    #[test]
    fn lacp_is_flow_stable() {
        let mut t = team_with_ports(Runner::Lacp, &[("a", 0), ("b", 0), ("c", 0)]);
        // Same flow key → same port, every time.
        for _ in 0..20 {
            assert_eq!(t.tx_port(42).unwrap(), t.tx_port(42).unwrap());
        }
        // Distribution across ports for varied keys.
        let mut seen = std::collections::HashSet::new();
        for k in 0..50u64 {
            seen.insert(t.tx_port(k).unwrap());
        }
        assert!(seen.len() > 1);
    }

    #[test]
    fn loadbalance_picks_shortest_queue() {
        let mut t = team_with_ports(Runner::LoadBalance, &[("a", 0), ("b", 0)]);
        t.tx(0).unwrap(); // a.tx_queue=1
        t.tx(0).unwrap(); // a again? tx_port picks min queue — b has 0
                          // After first tx a=1,b=0 → second pick should be b
        assert_eq!(t.ports[1].tx_queue, 1);
        assert_eq!(t.ports[0].tx_queue, 1);
    }

    #[test]
    fn apply_watch_reports_changes() {
        let mut t = team_with_ports(Runner::RoundRobin, &[("a", 0), ("b", 0)]);
        let changed = t.apply_watch(&[
            ("a".into(), true),  // already up — no change
            ("b".into(), false), // goes down
            ("zz".into(), true), // unknown port — ignored
        ]);
        assert_eq!(changed, vec!["b"]);
        assert_eq!(t.up_ports(), vec!["a"]);
    }

    #[test]
    fn runner_parse() {
        assert_eq!(Runner::parse("lacp"), Some(Runner::Lacp));
        assert_eq!(Runner::parse("rr"), Some(Runner::RoundRobin));
        assert_eq!(Runner::parse("nope"), None);
    }

    #[test]
    fn broadcast_returns_up_port() {
        let mut t = team_with_ports(Runner::Broadcast, &[("a", 0), ("b", 0)]);
        t.set_link("a", Link::Down).unwrap();
        assert_eq!(t.tx_port(0).unwrap(), 1); // only b is up
    }
}
