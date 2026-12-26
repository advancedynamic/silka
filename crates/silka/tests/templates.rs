//! The project templates, compiled and tested against this version of the
//! framework: a template that no longer builds fails here instead of in the
//! first minute of somebody's new project.

// `main` is each template's own; nothing calls it here.
#![allow(dead_code)]

#[path = "../../../templates/blank/src/main.rs"]
mod blank;
#[path = "../../../templates/dashboard/src/main.rs"]
mod dashboard;
#[path = "../../../templates/sidebar/src/main.rs"]
mod sidebar;
