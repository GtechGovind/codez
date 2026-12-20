//! The questions that wait for an answer, of all sessions: those of `ask`, and the plans that wait for the
//! user's approval. See `.context/pipeline.md`.
//!
//! The asking tool waits on the receiver it gets from [`Questions::ask`]; whoever answers sends on it. A lead's
//! `wait` watches [`Questions::changed`] to wake when one of its subchats asks.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use tokio::sync::{oneshot, watch};

use crate::domain::OpenQuestion;

/// What a waiting question gets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// An answer in words. For a plan, a change request.
    Text(String),
    /// The user approved the plan. Only a plan's question gets this.
    Approved,
}

/// Cheap to clone: the clones share everything.
#[derive(Clone, Default)]
pub struct Questions(Arc<Inner>);

#[derive(Default)]
struct Inner {
    open: Mutex<HashMap<String, Entry>>,
    /// Changes each time a question is asked.
    asked: watch::Sender<u64>,
}

struct Entry {
    question: OpenQuestion,
    /// A plan that waits for approval, rather than a question of `ask`.
    is_plan: bool,
    reply: oneshot::Sender<Reply>,
}

impl Questions {
    /// Adds a question. Its id is the id of the tool call that asks it.
    pub fn ask(&self, question: OpenQuestion, is_plan: bool) -> oneshot::Receiver<Reply> {
        let (reply, receiver) = oneshot::channel();
        self.lock().insert(question.id.clone(), Entry { question, is_plan, reply });
        self.0.asked.send_modify(|count| *count += 1);
        receiver
    }

    /// Answers the question `id` if one of `sessions` asked it. False if no such question waits.
    pub fn answer(&self, sessions: &[String], id: &str, reply: Reply) -> bool {
        let mut open = self.lock();
        let asked_by_them = open.get(id).is_some_and(|entry| sessions.contains(&entry.question.session_id));
        if !asked_by_them {
            return false;
        }
        let entry = open.remove(id).expect("checked above");
        // A receiver that is gone has stopped waiting.
        entry.reply.send(reply).is_ok()
    }

    /// Approves the plan that waits in `session`. False if none waits.
    pub fn approve_plan(&self, session: &str) -> bool {
        let mut open = self.lock();
        let id = open
            .iter()
            .find(|(_, entry)| entry.is_plan && entry.question.session_id == session)
            .map(|(id, _)| id.clone());
        let Some(entry) = id.and_then(|id| open.remove(&id)) else { return false };
        entry.reply.send(Reply::Approved).is_ok()
    }

    /// Takes a question away without an answer: it timed out or its task stopped. False if it was answered.
    pub fn remove(&self, id: &str) -> bool {
        self.lock().remove(id).is_some()
    }

    /// The questions of `ask` (not the plans) that these sessions asked, oldest first.
    pub fn of(&self, sessions: &[String]) -> Vec<OpenQuestion> {
        let open = self.lock();
        let mut questions: Vec<OpenQuestion> = open
            .values()
            .filter(|entry| !entry.is_plan && sessions.contains(&entry.question.session_id))
            .map(|entry| entry.question.clone())
            .collect();
        questions.sort_by(|a, b| a.asked_at.cmp(&b.asked_at).then_with(|| a.id.cmp(&b.id)));
        questions
    }

    /// Whether the question `id` still waits.
    pub fn is_open(&self, id: &str) -> bool {
        self.lock().contains_key(id)
    }

    /// Changes each time a question is asked.
    pub fn changed(&self) -> watch::Receiver<u64> {
        self.0.asked.subscribe()
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Entry>> {
        self.0.open.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Milliseconds since 1970.
pub fn now_ms() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map(|time| time.as_millis() as u64).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Question;

    fn open(id: &str, session: &str, asked_at: u64) -> OpenQuestion {
        let question = Question::from_input(&serde_json::json!({"question": "Which?"})).unwrap();
        OpenQuestion { id: id.into(), session_id: session.into(), question, asked_at, times_out_at: None }
    }

    #[tokio::test]
    async fn only_the_sessions_named_can_answer() {
        let questions = Questions::default();
        let changed = questions.changed();
        let reply = questions.ask(open("q1", "s1", 5), false);
        assert!(changed.has_changed().unwrap());
        assert!(!questions.answer(&["s2".into()], "q1", Reply::Text("no".into())));
        assert!(questions.answer(&["s1".into()], "q1", Reply::Text("yes".into())));
        assert_eq!(reply.await.unwrap(), Reply::Text("yes".into()));
        assert!(!questions.is_open("q1"));
    }

    #[test]
    fn plans_are_not_listed_and_the_oldest_comes_first() {
        let questions = Questions::default();
        let _a = questions.ask(open("b", "s1", 9), false);
        let _b = questions.ask(open("a", "s2", 3), false);
        let _plan = questions.ask(open("p", "s1", 1), true);
        let ids: Vec<String> =
            questions.of(&["s1".into(), "s2".into()]).into_iter().map(|question| question.id).collect();
        assert_eq!(ids, ["a", "b"]);
        assert!(questions.approve_plan("s1"));
        assert!(!questions.approve_plan("s1"));
    }
}
