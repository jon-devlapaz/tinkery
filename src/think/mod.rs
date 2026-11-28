//! Think: turning a messy brain dump into a goal the person confirms, then saving it to a session.
//!
//! A reading uses the words the person provides. Garden selection files the result separately.
//! [`brain_dump`] is the screen and conversation, [`drafting`] the bounded
//! model call, and [`crate::think_record`] the file a confirmed session leaves behind. Think hands a saved
//! goal on only through `seed_me`.

pub mod brain_dump;
mod canvas;
pub mod drafting;
pub(crate) mod garden_picker;
mod note;
#[cfg(test)]
mod note_tests;

pub use note::{Motion, Note};
