#![forbid(unsafe_code)]

pub mod executor;
pub mod agent_effect; // iws-ipp expose trusted Executor-bound Agent effect reservations 2026-12-02-15-02
pub mod authorization; // iws-ipp expose the scoped delegated-grant policy 2026-12-02-12-27
pub mod ports;
pub mod records;
pub mod routing;
