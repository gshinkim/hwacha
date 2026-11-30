//! PathwayDesigner as a library, for an egui app that shows the editor in one
//! of its own panels: [`PathwayApp::embedded`], then [`PathwayApp::show`] each
//! frame. The `pathway-designer` binary (main.rs) is the app on its own.
#![allow(dead_code)]

mod annotate_tab;
mod annotation_panel;
mod antimony_panel;
mod app;
mod autosave;
mod canvas;
mod clipboard;
mod document;
mod entry_names;
mod events_tab;
mod export;
mod files;
mod fonts;
mod gallery;
mod help;
mod inspector;
mod kegg_names;
mod keys_help;
#[cfg(target_os = "macos")]
mod macos_menu;
mod marks;
mod my_styles;
mod prefs;
#[cfg(not(target_arch = "wasm32"))]
mod recent;
mod renderer;
mod samples;
mod structure_panel;
mod styles_panel;
mod tree;
#[cfg(target_arch = "wasm32")]
mod web;

pub use app::PathwayApp;
