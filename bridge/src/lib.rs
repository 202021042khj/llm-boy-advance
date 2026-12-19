//! LLM Boy Advance bridge library (spec §10.1). M3: LBA-Link v1 host side
//! (`protocol`), transports, host app, ROM link sim. M4: providers, discovery, security.

pub mod discovery;
pub mod driver;
pub mod host_app;
pub mod protocol;
pub mod providers;
pub mod security;
pub mod transport;
#[cfg(feature = "romsim")]
pub mod romsim;
