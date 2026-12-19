//! LLM Boy Advance bridge library (spec §10.1). M3 scope: LBA-Link v1 host side
//! (`protocol`), transports (`transport`), a minimal host app for link tests
//! (`host_app`), and the host-compiled ROM link layer (`romsim`, feature "romsim")
//! used by cross tests, deadlock tests and the fuzzer.

pub mod driver;
pub mod host_app;
pub mod protocol;
pub mod transport;
#[cfg(feature = "romsim")]
pub mod romsim;
