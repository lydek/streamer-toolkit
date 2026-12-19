//! 虛擬形象 (thin module): VTuber Plus interactions, named lists of 1 to 5 steps, run one at a time through the
//! Host's VTuber Plus connection.

mod application;
mod domain;
mod infrastructure;

pub use application::{Link, LinkError};
pub use domain::{
    Face, MAX_COUNT, MAX_DAMAGE, MAX_ITEM, MAX_NAME, MAX_SECONDS, MAX_SENDS_PER_SECOND, MAX_STEPS,
    MAX_THROWS_PER_SECOND, MAX_TOTAL, Trigger,
};
pub use infrastructure::{Interactions, db::MIGRATOR, openapi, routes, start};
