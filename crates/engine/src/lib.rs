//! Battle tracking engine for Nuclear Thunder Live.
//!
//! The engine has no user interface. Only two parts of it use the network:
//! `link` reads the game's own page on this computer (127.0.0.1:8111), and
//! `serve` shows the app in a browser tab and, when the user switches that on,
//! on phones in the same local network.

#[cfg(any(feature = "link", feature = "report"))]
pub mod blackbox;
pub mod colours;
pub mod console;
pub mod convoy;
#[cfg(feature = "link")]
pub mod diary;
pub mod engine;
pub mod feed;
pub mod geo;
#[cfg(feature = "link")]
pub mod host;
#[cfg(feature = "serve")]
pub mod http;
pub mod ident;
pub mod keep;
pub mod ledger;
#[cfg(feature = "link")]
pub mod link;
pub mod lite;
pub mod pack;
#[cfg(feature = "report")]
pub mod report;
pub mod roads;
#[cfg(feature = "serve")]
pub mod serve;
pub mod sim;
#[cfg(feature = "link")]
pub mod tape;
pub mod telemetry;
pub mod world;

pub use engine::{Engine, Settings, Snapshot};
pub use pack::Pack;
