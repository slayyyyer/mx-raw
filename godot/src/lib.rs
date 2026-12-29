//! MX Raw's own bike, ground and files, drawn by Godot.
mod auto;
mod blur;
mod clods;
mod dust;
mod game;
mod grass;
mod ground;
mod keys;
mod make;
mod over;
mod paint;
mod props;
mod quality;
mod rider;
mod roost;
mod scene;
mod smooth;
mod sky;
mod soil;

struct Add;

#[godot::prelude::gdextension]
unsafe impl godot::prelude::ExtensionLibrary for Add {}
