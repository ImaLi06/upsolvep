//! The message line: `Message`, the line itself (an error or information),
//! and its wording, the one place that turns what an action returned (an
//! `Error`, or a reload that failed after a write) into text.

use crate::app::Done;
use crate::error::{Error, Result};

/// What the user tried to do: an error message starts with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    SaveProblem,
    /// Mark it solved or unsolved.
    UpdateProblem,
    DeleteProblem,
    CreateContest,
    SaveNote,
    DeleteNote,
    SaveFilter,
    LoadFilter,
    DeleteFilter,
}

impl Action {
    /// "Cannot <do it>", the start of the message when it fails.
    fn failed(self) -> &'static str {
        match self {
            Action::SaveProblem => "Cannot save the problem",
            Action::UpdateProblem => "Cannot update the problem",
            Action::DeleteProblem => "Cannot delete the problem",
            Action::CreateContest => "Cannot create the contest",
            Action::SaveNote => "Cannot save the note",
            Action::DeleteNote => "Cannot delete the note",
            Action::SaveFilter => "Cannot save the filter",
            Action::LoadFilter => "Cannot load the filter",
            Action::DeleteFilter => "Cannot delete the filter",
        }
    }

    /// What was done, the start of the message when a reload after it
    /// failed.
    fn done(self) -> &'static str {
        match self {
            Action::SaveProblem => "The problem was saved",
            Action::UpdateProblem => "The problem was updated",
            Action::DeleteProblem => "The problem was deleted",
            Action::CreateContest => "The contest was created",
            Action::SaveNote => "The note was saved",
            Action::DeleteNote => "The note was deleted",
            Action::SaveFilter => "The filter was saved",
            Action::LoadFilter => "The filter was loaded",
            Action::DeleteFilter => "The filter was deleted",
        }
    }
}

/// The message for error `e` of `action`: what failed, then why.
pub fn error_text(action: Action, e: &Error) -> String {
    format!("{}: {e}", action.failed())
}

/// The message for reload error `e`, after `action` was done.
pub fn stale_text(action: Action, e: &Error) -> String {
    format!(
        "{}, but the screen could not be updated: {e}",
        action.done()
    )
}

/// What a message line holds: an error (red) or information.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Error,
    Info,
}

/// The message line: one line in the key bar, lasting one key. Empty when
/// there is nothing to say.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Message {
    /// `None` when empty.
    shown: Option<(Kind, String)>,
}

impl Message {
    /// Show `text` as an error.
    pub fn error(&mut self, text: String) {
        self.shown = Some((Kind::Error, text));
    }

    /// Show `text` as information, unless an error is shown: an error is
    /// never replaced by information.
    pub fn info(&mut self, text: String) {
        if self.kind() != Some(Kind::Error) {
            self.shown = Some((Kind::Info, text));
        }
    }

    /// Forget it (at the next key).
    pub fn clear(&mut self) {
        self.shown = None;
    }

    /// The text, empty if there is none.
    pub fn text(&self) -> &str {
        self.shown.as_ref().map_or("", |(_, text)| text)
    }

    /// Error or information; `None` if empty.
    pub fn kind(&self) -> Option<Kind> {
        self.shown.as_ref().map(|&(kind, _)| kind)
    }

    /// Whether it says nothing.
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.shown.is_none()
    }
}

/// Report the result of `action`, a write: on error its message, if done
/// but a reload failed that one. Returns the value if the write was done.
pub fn report<T>(message: &mut Message, action: Action, result: Result<Done<T>>) -> Option<T> {
    match result {
        Ok(done) => {
            if let Some(e) = &done.stale {
                message.error(stale_text(action, e));
            }
            Some(done.value)
        }
        Err(e) => {
            message.error(error_text(action, &e));
            None
        }
    }
}

/// Report the result of `action`, which writes nothing: on error its
/// message. Returns the value on success.
pub fn report_error<T>(message: &mut Message, action: Action, result: Result<T>) -> Option<T> {
    result
        .map_err(|e| message.error(error_text(action, &e)))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::db;
    use crate::model::Selection;

    fn app() -> App {
        App::new(db::open_in_memory().unwrap()).unwrap()
    }

    #[test]
    fn error_says_what_failed_and_why() {
        let mut app = app();
        let mut message = Message::default();
        let result = app.delete_saved_filter(app.default_filter_id());
        assert_eq!(report(&mut message, Action::DeleteFilter, result), None);
        assert_eq!(
            message.text(),
            "Cannot delete the filter: the default filter cannot be deleted"
        );
    }

    #[test]
    fn done_returns_value_and_says_nothing() {
        let mut app = app();
        let mut message = Message::default();
        let result = app.save_filter_as(&Selection::default(), "Mine");
        let id = report(&mut message, Action::SaveFilter, result).unwrap();
        assert_eq!(app.saved_filters()[0].id, id);
        assert!(message.is_empty());
    }

    #[test]
    fn failed_reload_is_reported_but_value_returned() {
        let mut message = Message::default();
        let failed = crate::error::Error::NotFound {
            entity: crate::error::Entity::Problem,
        };
        let done = Done {
            value: 7,
            stale: Some(failed),
        };
        assert_eq!(
            report(&mut message, Action::DeleteFilter, Ok(done)),
            Some(7)
        );
        assert_eq!(
            message.text(),
            "The filter was deleted, but the screen could not be updated: \
             the problem no longer exists"
        );
    }

    #[test]
    fn error_of_an_action_that_writes_nothing() {
        let mut app = app();
        let mut message = Message::default();
        let result = app.activate_filter(crate::db::testing::unknown());
        assert_eq!(report_error(&mut message, Action::LoadFilter, result), None);
        assert_eq!(
            message.text(),
            "Cannot load the filter: the filter no longer exists"
        );
        assert_eq!(
            report_error(&mut message, Action::LoadFilter, Ok(3)),
            Some(3)
        );
    }

    #[test]
    fn info_never_replaces_an_error() {
        let mut message = Message::default();
        message.error("Cannot save the filter: oops".into());
        message.info("Saved".into());
        assert_eq!(message.text(), "Cannot save the filter: oops");
        assert_eq!(message.kind(), Some(Kind::Error));
        message.clear();
        assert!(message.is_empty());
        message.info("Saved".into());
        message.info("Saved again".into());
        assert_eq!(message.text(), "Saved again", "info replaces info");
        assert_eq!(message.kind(), Some(Kind::Info));
        message.error("Cannot save".into());
        assert_eq!(message.kind(), Some(Kind::Error), "an error replaces info");
    }

    #[test]
    fn delete_error_names_what_is_gone() {
        let gone = crate::error::Error::NotFound {
            entity: crate::error::Entity::Problem,
        };
        assert_eq!(
            error_text(Action::DeleteProblem, &gone),
            "Cannot delete the problem: the problem no longer exists"
        );
        let note_gone = crate::error::Error::NotFound {
            entity: crate::error::Entity::Note,
        };
        assert_eq!(
            error_text(Action::DeleteNote, &note_gone),
            "Cannot delete the note: the note no longer exists"
        );
    }

    #[test]
    fn invalid_link_of_a_note_says_so() {
        let mut app = app();
        let mut message = Message::default();
        let mut linked = crate::model::NoteFields {
            title: "Linked".into(),
            ..crate::model::NoteFields::default()
        };
        linked.problem_ids.insert(crate::db::testing::unknown());
        let result = app.save_note(None, &linked);
        assert_eq!(report(&mut message, Action::SaveNote, result), None);
        assert_eq!(
            message.text(),
            "Cannot save the note: the note refers to something that no longer exists"
        );
    }

    #[test]
    fn hidden_info_does_not_replace_a_failed_reload() {
        // What the problem form does after a save: report, then info.
        let mut message = Message::default();
        let done = Done {
            value: (),
            stale: Some(crate::error::Error::NotFound {
                entity: crate::error::Entity::Note,
            }),
        };
        assert!(report(&mut message, Action::SaveProblem, Ok(done)).is_some());
        message.info("Saved, but the active filter hides it".into());
        assert_eq!(
            message.text(),
            "The problem was saved, but the screen could not be updated: \
             the note no longer exists"
        );
    }
}
