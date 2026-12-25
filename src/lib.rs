//! SigmaOS-team — Linux team driver model: runners, ports, link-watch
//! failover for SigmaOS.
//!
//! [`team`] provides the `Team`/`Port`/`Runner`/`LinkWatch` model with
//! per-mode TX selection (roundrobin, activebackup, broadcast, lacp,
//! loadbalance) and link-state management. [`store`] persists team
//! configs as atomic JSON.
//!
//! Mechanism only — no netlink, no sockets; callers feed link states
//! from their probe backends (ethtool/arp/NSNAping) via
//! `apply_watch`/`set_link`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod store;
pub mod team;

pub use store::{default_state_path, load, save, StoreError};
pub use team::{Link, LinkWatch, Port, Runner, Team, TeamError, TeamResult};
