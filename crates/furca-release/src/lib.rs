//! furca-release: the release engine of the lacodda line, read from a
//! repository's `release.toml`.
//!
//! A release is the end of a stage, done as a machine of steps rather than by
//! hand: propose the next number, check that every shop window agrees, bump,
//! write the changelog, run the gate, commit, push, wait for CI, tag, wait
//! for the publish, check the shop windows, install for the owner and prove
//! it, deploy, and tell the owner's record. [`Release::plan`] says what the
//! next release is and what stands in its way, and changes nothing;
//! [`Release::run`] carries the plan out and stops at the first red step;
//! [`Release::resume`] carries a stopped run on; [`Release::verify`] reads
//! the shop windows of any release. See ADR 0006, 0007 and 0008.
//!
//! ```no_run
//! use furca_release::{Release, Sources};
//!
//! let release = Release::open(".")?;
//! let plan = release.plan(&Sources {
//!     registries: Some(&furca_release::Http::default()),
//!     record: Some(&furca_release::Rigger),
//!     now: std::time::SystemTime::now(),
//! })?;
//! for check in &plan.checks {
//!     println!("{:?} {}: {}", check.status, check.name, check.summary);
//! }
//! # Ok::<(), furca_release::Error>(())
//! ```

mod bump;
mod changelog;
mod channels;
mod commits;
mod config;
mod due;
mod error;
mod feed;
pub mod hosting;
mod install;
mod locks;
mod manifest;
pub mod message;
mod patience;
mod plan;
mod record;
mod registry;
mod run;
mod tasks;
mod texts;
mod verify;
mod version;
mod workflow;

pub use bump::Touched;
pub use channels::{CHANNELS, Channels, Listed, Offer, Offers, PutOut};
pub use commits::{Change, Tally};
pub use config::{
    Ci, Config, Deploy, FILE, Gate, Install, Package, PageAssets, Post, Project, Provider,
    Registry, Updates,
};
pub use due::{Due, Occasion};
pub use error::Error;
pub use feed::{Bundle, FEED, Feed};
pub use install::{INSTALLERS, Local, Machine, Output, TARGET};
pub use manifest::Field;
pub use patience::{Passing, Patience, Patient, Unanswered};
pub use plan::{
    Check, CiStep, Edit, Origin, Plan, Proposal, Publish, Release, Sources, Status, Steps, Would,
};
pub use record::{Kept, Reading, Record, Rigger, Shipped, Stage};
pub use registry::{Http, Registries};
pub use run::{
    Abandoned, CHECKPOINT, ForgeFor, LOCK, Report, Runner, STEPS, Step, StepStatus, Told, UnderWay,
    running,
};
pub use tasks::Task;
pub use texts::Mention;
pub use verify::{Shops, Verified, Web};
pub use version::Bump;
