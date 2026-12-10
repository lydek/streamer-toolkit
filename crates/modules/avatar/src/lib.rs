//! 虛擬形象 (thin module): VTuber Plus interactions, named lists of 1 to 5 steps, run one at a time through the
//! Host's VTuber Plus connection.

mod application;
mod domain;
mod infrastructure;

pub use application::{Link, LinkError};
pub use domain::{Face, Trigger};
pub use infrastructure::{Interactions, db::MIGRATOR, openapi, routes, start};
