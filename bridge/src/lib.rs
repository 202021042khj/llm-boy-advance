//! LLM Boy Advance bridge library (spec §10.1). M3: LBA-Link v1 host side
//! (`protocol`), transports, host app, ROM link sim. M4: providers, discovery, security.

pub mod agent;
pub mod approval;
pub mod chat;
pub mod discovery;
pub mod driver;
pub mod host_app;
pub mod ime_ja;
pub mod protocol;
pub mod policy;
pub mod providers;
pub mod security;
pub mod tools;
pub mod transport;
#[cfg(feature = "romsim")]
pub mod romsim;
#[cfg(feature = "romtext")]
pub mod romtext;
pub mod wrap;
