//! # silka-roster
//!
//! A team roster, built to give four `silka-widgets` components their first
//! real caller outside their own gallery card.
//!
//! ```text
//! cargo run -p silka-roster
//! cargo run -p silka-roster -- --preset tailwind --appearance dark
//! ```
//!
//! ## What it is here to demonstrate
//!
//! | Component | Where it earns its keep here |
//! |---|---|
//! | [`silka_widgets::sheet()`] | [`invite`] — a modal form that has to be answered before the roster is reachable again |
//! | [`silka_widgets::drawer()`] | [`detail`] — a **non-modal** inspector: switching which member it describes never requires closing it first |
//! | [`silka_widgets::hover_card()`] | the team lead's mention in the header — resting on the name previews their bio, and travelling from the mention onto the card itself keeps it open |
//! | [`silka_widgets::skeleton()`] | [`roster`] — placeholder rows shown for the same count and shape the real rows need, so revealing them does not jump the layout |
//!
//! `--preset` and `--appearance` set the **starting** theme; the top bar's
//! sun/moon button changes it live from there.

mod anchor;
mod app;
mod data;
mod detail;
mod hover;
mod invite;
mod roster;
mod state;

#[cfg(test)]
mod tests;

fn main() -> silka::Result {
    app::app().theme_args().run(app::shell)
}
