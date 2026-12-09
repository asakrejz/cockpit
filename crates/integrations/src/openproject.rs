//! OpenProject (REST API v3, HAL+JSON): read work packages, their comments and the lookups the
//! pickers need, map them onto `cockpit-core`, and write what the ticket module sends.

mod client;
pub mod dto;
mod map;
pub mod requests;
pub mod schema;

pub use client::{MAX_WORK_PACKAGES, OpenProjectClient, WorkPackagePage};
pub use map::{
    Lookups, comments_to_core, item_key, priority_of, status_of, version_to_sprint,
    work_package_id, work_package_to_item,
};

#[cfg(test)]
mod tests;
