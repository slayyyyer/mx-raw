//! MX Raw: a motocross game that reads MX Simulator's own files.

/// The game's own, from `Cargo.toml`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod bike;
pub mod bind;
pub mod build;
pub mod cloth;
pub mod config;
pub mod crash;
pub mod demo;
pub mod dirt;
pub mod engine;
pub mod fall;
pub mod figure;
pub mod files;
pub mod gates;
pub mod ghost;
pub mod glare;
pub mod hair;
pub mod hands;
pub mod home;
pub mod jm;
pub mod kit;
pub mod look;
pub mod machine;
pub mod noise;
pub mod play;
pub mod pose;
pub mod props;
pub mod ride;
pub mod rig;
pub mod sculpt;
pub mod seq;
pub mod setup;
pub mod solve;
pub mod sound;
pub mod spray;
pub mod start;
pub mod track;
pub mod ui;
pub mod view;
