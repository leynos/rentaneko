//! Manage private Simulacat Core processes for GitHub client tests.

mod simulator;

pub use simulator::{
    ObservationSnapshot,
    RequestObservation,
    Simulator,
    SimulatorConfig,
    SimulatorError,
};

#[cfg(doctest)]
#[doc = include_str!("../docs/users-guide.md")]
mod users_guide {}
