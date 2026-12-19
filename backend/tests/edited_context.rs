//! Story 5: edit the context.

mod support;

use std::{fs, path::PathBuf, sync::Arc};

use codez_backend::{
    agent::run_task,
    domain::Message,
    llm::AiClient,
    project::Project,
    session::{Session, SessionStore},
    tools::Tools,
};
use support::{FakeAi, FakeReply, anthropic, bash_path, error};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

const LONG: &str = "a very long message";

struct Setup {
    home: TempDir,
    store: SessionStore,
    session: Session,
}

impl Setup {
    /// A session with one finished task. Its first message is [`LONG`].
    async fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let store = SessionStore::new(home.path().join("sessions"));
        let session = store.create(home.path()).unwrap();
        let mut setup = Self { home, store, session };
        setup.run(LONG, vec![anthropic("Noted.", &[])]).await;
        setup
    }

    async fn run(&mut self, text: &str, replies: Vec<FakeReply>) -> FakeAi {
        let ai = FakeAi::start(replies).await;
        let settings = ai.settings("claude-opus-5-5");
        let client = AiClient::new(&settings, Some("test-key".into())).unwrap();
        let index = Arc::new(Project::new(self.home.path()));
        let tools = Tools::new(self.home.path(), &settings, index, Default::default()).unwrap();
        self.session.add_user_message(Message::user(text));
        run_task(&client, &tools, &mut self.session, &Vec::new, &CancellationToken::new(), &|_| {})
            .await
            .unwrap();
        self.session.save().unwrap();
        ai
    }

    fn file(&self) -> PathBuf {
        self.session.transcript.file().into()
    }

    /// A command with which the AI shortens the first message. The `sed` of macOS needs a suffix after
    /// `-i`.
    fn shorten(&self) -> String {
        format!("sed -i.old 's/{LONG}/short/' '{}' && echo edited", bash_path(&self.file()))
    }
}

#[tokio::test]
async fn an_edit_by_the_ai_is_used_next() {
    let mut setup = Setup::new().await;
    let replies = vec![anthropic("Cleaning.", &[&setup.shorten()]), anthropic("Done.", &[])];
    let ai = setup.run("Clean up", replies).await;

    let requests = ai.requests();
    assert!(requests[0]["system"].to_string().contains(&bash_path(&setup.file())));
    assert_eq!(requests[1]["messages"][0]["content"], "short");
    let second = requests[1]["messages"].to_string();
    assert!(second.contains("edited\\n[exit 0"), "the output of the same turn is kept");
    assert!(second.contains("Your edited transcript was loaded (3 -> 3 messages)"));
}

#[tokio::test]
async fn an_edit_made_while_closed_is_used() {
    let setup = Setup::new().await;
    let edited = fs::read_to_string(setup.file()).unwrap().replace(LONG, "short");
    fs::write(setup.file(), edited).unwrap();

    let session = setup.store.open(&setup.session.info.id).unwrap();
    assert!(session.transcript.is_on_trial());
    assert_eq!(session.transcript.messages()[0], Message::user("short"));
}

#[tokio::test]
async fn a_broken_edit_is_ignored() {
    let mut setup = Setup::new().await;
    let break_it = format!("echo broken > '{}'", bash_path(&setup.file()));
    let ai = setup.run("Clean up", vec![anthropic("Cleaning.", &[&break_it]), anthropic("Done.", &[])]).await;

    let second = ai.requests()[1]["messages"].to_string();
    assert!(second.contains(LONG));
    assert!(second.contains("Your edit of the transcript was ignored"));
    assert!(fs::read_to_string(setup.file()).unwrap().contains(LONG));
}

#[tokio::test]
async fn a_refused_edit_is_rolled_back() {
    let mut setup = Setup::new().await;
    let shorten = setup.shorten();
    let replies =
        vec![anthropic("Cleaning.", &[&shorten]), error(400, "bad message"), anthropic("Done.", &[])];
    let ai = setup.run("Clean up", replies).await;

    assert_eq!(ai.requests()[1]["messages"][0]["content"], "short");
    assert_eq!(ai.requests()[2]["messages"][0]["content"], LONG);
    let third = ai.requests()[2]["messages"].to_string();
    assert!(third.contains("edited\\n[exit 0"), "the output of the same turn is kept");
    assert!(third.contains("refused your edited transcript") && third.contains("bad message"));
    assert!(!setup.session.transcript.is_on_trial());
}

#[tokio::test]
async fn a_refused_edit_keeps_my_new_message() {
    let mut setup = Setup::new().await;
    let edited = fs::read_to_string(setup.file()).unwrap().replace(LONG, "short");
    fs::write(setup.file(), edited).unwrap();
    setup.session = setup.store.open(&setup.session.info.id).unwrap();

    let ai = setup.run("My new question", vec![error(400, "bad message"), anthropic("Done.", &[])]).await;
    let second = ai.requests()[1]["messages"].to_string();
    assert!(second.contains(LONG) && second.contains("My new question"));
}

#[tokio::test]
async fn an_edit_drops_old_reasoning() {
    let mut setup = Setup::new().await;
    let replies = vec![anthropic("Cleaning.", &[&setup.shorten()]), anthropic("Done.", &[])];
    let ai = setup.run("Clean up", replies).await;

    assert!(ai.requests()[0].to_string().contains("signed"));
    assert!(!ai.requests()[1].to_string().contains("signed"));
}

#[tokio::test]
async fn an_edit_of_an_older_version_is_kept_aside() {
    let mut setup = Setup::new().await;
    // The user opens the file in an editor, then a task writes more turns.
    let old = fs::read_to_string(setup.file()).unwrap();
    setup.run("Next question", vec![anthropic("Answer.", &[])]).await;
    fs::write(setup.file(), old.replace(LONG, "short")).unwrap();

    let ai = setup.run("And now?", vec![anthropic("Still here.", &[])]).await;
    let sent = ai.requests()[0]["messages"].to_string();
    assert!(sent.contains(LONG) && sent.contains("Next question"), "nothing is lost: {sent}");
    assert!(sent.contains("made from an older version of the file"));
    let kept = fs::read_to_string(setup.session.transcript.rejected_file()).unwrap();
    assert!(kept.contains("short"));
}

#[tokio::test]
async fn an_edit_with_a_byte_order_mark_is_used() {
    let setup = Setup::new().await;
    let edited = fs::read_to_string(setup.file()).unwrap().replace(LONG, "short");
    fs::write(setup.file(), format!("\u{feff}{edited}")).unwrap();

    let session = setup.store.open(&setup.session.info.id).unwrap();
    assert_eq!(session.transcript.messages()[0], Message::user("short"));
}

#[tokio::test]
async fn an_edit_after_a_refused_one_is_taken_in() {
    let mut setup = Setup::new().await;
    // The AI's edit adds messages, the provider refuses it, then the file is edited again.
    // Made here and copied in by the command, so that the test needs no other program. Without a revision,
    // the edit is taken in.
    let mut grown: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(setup.file()).unwrap()).unwrap();
    let messages: Vec<_> = grown["messages"].as_array().unwrap().iter().cycle().take(9).cloned().collect();
    grown = serde_json::json!({ "messages": messages });
    let grown_file = setup.home.path().join("grown.json");
    fs::write(&grown_file, grown.to_string()).unwrap();
    let grow = format!("cp '{}' '{}'", bash_path(&grown_file), bash_path(&setup.file()));
    let replies = vec![anthropic("Growing.", &[&grow]), error(400, "bad message"), anthropic("Done.", &[])];
    setup.run("Grow it", replies).await;
    assert!(fs::read_to_string(setup.file()).unwrap().contains("refused your edited transcript"));

    let edited = fs::read_to_string(setup.file()).unwrap().replace(LONG, "short");
    fs::write(setup.file(), edited).unwrap();
    setup.session.save().unwrap();
    assert_eq!(setup.session.transcript.messages()[0], Message::user("short"));
}
