//! Story 8: know my project.

mod support;

use std::{
    fs,
    path::Path,
    sync::Arc,
    thread::sleep,
    time::{Duration, SystemTime},
};

use codez_backend::{
    Backend,
    agent::run_task,
    domain::Message,
    llm::AiClient,
    project::{Project, Refreshed, map::map, search::search},
    session::SessionStore,
    tools::{Tools, remember, search as search_tool},
};
use serde_json::json;
use support::{FakeAi, anthropic, test_keys};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

const AGENT: &str = "/// Works on one user message until the AI replies.\npub async fn run_task(ai: &Ai) -> Result<()> {\n    run_tools(ai);\n    send(ai);\n}\n\nfn run_tools(ai: &Ai) {\n    record_output();\n}\n";
const CLIENT: &str = "/// Retries when the provider is busy.\npub async fn send(ai: &Ai) {\n    wait(RETRY_WAITS);\n}\n\nconst RETRY_WAITS: [u64; 2] = [1, 2];\n";
const OUTPUT: &str = "/// Keeps what a tool printed.\npub fn record_output() {}\n\npub fn trim() {}\n";

/// A small project in a temporary folder, and its index in another one.
struct Setup {
    folder: TempDir,
    home: TempDir,
    project: Arc<Project>,
}

impl Setup {
    fn new() -> Self {
        let (folder, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        write(folder.path(), "src/agent.rs", AGENT);
        write(folder.path(), "src/llm/client.rs", CLIENT);
        write(folder.path(), "src/tools/output.rs", OUTPUT);
        write(folder.path(), "README.md", "# Demo\n\nA demo project.\n");
        let project = Arc::new(Project::new(folder.path()));
        Self { folder, home, project }
    }

    fn search(&self, queries: &[&str]) -> String {
        let queries: Vec<String> = queries.iter().map(|query| query.to_string()).collect();
        self.project.with_fresh(|index| search(index, &queries, None)).unwrap().unwrap()
    }

    fn map(&self) -> String {
        self.project.with_fresh(|index| map(index)).unwrap().unwrap()
    }
}

/// Writes a file with a time a minute ago: a file changed in the last seconds is read again at each refresh.
fn write(folder: &Path, path: &str, text: &str) {
    let file = folder.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, text).unwrap();
    let old = SystemTime::now() - Duration::from_secs(60);
    fs::File::options().write(true).open(&file).unwrap().set_modified(old).unwrap();
}

/// The hit lines of a search, without the first line and the folder lines.
fn hits(found: &str) -> Vec<&str> {
    found.lines().skip(1).filter(|line| line.starts_with("  ")).map(str::trim).collect()
}

#[tokio::test]
async fn opening_a_folder_builds_the_index() {
    let (folder, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    write(folder.path(), "main.py", "def main():\n    pass\n");
    write(folder.path(), ".env", "SECRET=only-a-test\n");
    let backend = Backend::new(home.path(), test_keys("project-open"));
    backend.create_session(folder.path()).unwrap();

    let index = folder.path().join(".codez/index.json");
    for _ in 0..100 {
        if index.exists() {
            break;
        }
        sleep(Duration::from_millis(50));
    }
    let stored = fs::read_to_string(&index).unwrap();
    assert!(stored.contains("\"main\""));
    assert!(!stored.contains("only-a-test"), "a secret never goes into the index");
}

#[test]
fn only_changed_files_are_indexed() {
    let setup = Setup::new();
    assert_eq!(setup.project.refresh().unwrap(), Refreshed { read: 4, removed: 0 });
    assert_eq!(setup.project.refresh().unwrap(), Refreshed::default());

    write(setup.folder.path(), "src/llm/client.rs", &format!("{CLIENT}\nfn connect() {{}}\n"));
    fs::remove_file(setup.folder.path().join("README.md")).unwrap();
    assert_eq!(setup.project.refresh().unwrap(), Refreshed { read: 1, removed: 1 });

    // A new Project reads the stored index, and has nothing to read again.
    let Setup { folder, project, .. } = setup;
    drop(project);
    let again = Project::new(folder.path());
    assert_eq!(again.refresh().unwrap(), Refreshed::default());
}

#[test]
fn subqueries_are_merged_and_ranked() {
    let setup = Setup::new();
    let found = setup.search(&["run task", "tool output"]);
    let hits = hits(&found);

    assert!(found.starts_with("search: 2 queries"), "{found}");
    assert!(hits[0].starts_with("src/agent.rs:1-6  pub async fn run_task("), "{found}");
    assert!(
        hits.iter().any(|hit| hit.starts_with("src/tools/output.rs:1-3  pub fn record_output()")),
        "{found}"
    );
    assert!(hits[0].ends_with("// Works on one user message until the AI replies."), "{found}");
    let mut unique = hits.clone();
    unique.dedup();
    assert_eq!(unique.len(), hits.len());
}

#[test]
fn words_find_their_other_forms() {
    let setup = Setup::new();
    let found = setup.search(&["retrying waits"]);
    assert!(hits(&found)[0].contains("RETRY_WAITS") || hits(&found)[0].contains("send"), "{found}");
}

#[test]
fn few_hits_expand_along_the_graph() {
    let setup = Setup::new();
    let found = setup.search(&["run_tools"]);

    assert!(found.contains("2 shown, 2 related."), "{found}");
    let related = "src/tools/output.rs:1-3  pub fn record_output() {}  // Keeps what a tool printed.  (related: used by run_tools)";
    assert!(hits(&found).contains(&related), "{found}");
}

#[test]
fn stale_summaries_are_dropped() {
    let setup = Setup::new();
    setup.project.remember("src/llm/", "Talks to the AI providers.").unwrap();
    setup.project.remember("project", "Tests: cargo test.").unwrap();
    assert!(setup.map().contains("- src/llm: Talks to the AI providers."));
    assert!(setup.search(&["send"]).contains("src/llm/ (Talks to the AI providers.)"));

    // An edit keeps it, so that the agent's own changes do not drop what it wrote.
    write(setup.folder.path(), "src/llm/client.rs", &format!("{CLIENT}\nfn connect() {{}}\n"));
    assert!(setup.map().contains("- src/llm: Talks to the AI providers."));

    write(setup.folder.path(), "src/llm/stream.rs", "fn read() {}\n");
    let map = setup.map();
    assert!(!map.contains("Talks to the AI providers."), "{map}");
    assert!(map.contains("- project: Tests: cargo test."), "{map}");
}

#[test]
fn folders_can_be_named_in_many_ways() {
    let setup = Setup::new();
    let absolute = format!("{}/src/llm", setup.folder.path().display());
    for (folder, kept) in
        [("src\\tools\\", "src/tools"), (absolute.as_str(), "src/llm"), ("./src/agent.rs", "src")]
    {
        assert_eq!(setup.project.remember(folder, "x").unwrap().as_deref(), Some(kept), "{folder}");
    }
    // A folder called `project` is not the whole project.
    write(setup.folder.path(), "project/a.rs", "fn a() {}\n");
    setup.project.remember("project", "The whole thing.").unwrap();
    setup.project.remember("./project", "Only the folder.").unwrap();
    let map = setup.map();
    assert!(
        map.contains("- project: The whole thing.") && map.contains("- project: Only the folder."),
        "{map}"
    );
}

#[test]
fn a_damaged_index_is_put_aside_and_built_again() {
    let setup = Setup::new();
    let file = setup.project.index_file().to_owned();
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "{").unwrap();
    assert_eq!(setup.project.refresh().unwrap().read, 4);
    assert_eq!(fs::read_to_string(file.with_extension("json.bad")).unwrap(), "{");
}

#[test]
fn the_index_folder_inside_the_project_is_not_indexed() {
    let folder = tempfile::tempdir().unwrap();
    write(folder.path(), "a.rs", "fn a() {}\n");
    let project = Project::new(folder.path());
    assert_eq!(project.refresh().unwrap().read, 1);
    project.remember(".", "Root.").unwrap();
    assert_eq!(project.refresh().unwrap(), Refreshed::default());

    write(folder.path(), ".codez/notes.md", "x\n");
    write(folder.path(), "node_modules/x/index.js", "function x() {}\n");
    assert_eq!(project.refresh().unwrap(), Refreshed::default());
}

#[test]
fn the_index_is_kept_in_the_project_and_out_of_git() {
    let folder = tempfile::tempdir().unwrap();
    write(folder.path(), "a.rs", "fn a() {}\n");
    let project = Project::new(folder.path());
    assert_eq!(project.index_file(), folder.path().join(".codez/index.json"));
    project.refresh().unwrap();
    project.remember(".", "Root.").unwrap();
    assert!(project.index_file().exists());
    assert_eq!(fs::read_to_string(folder.path().join(".codez/.gitignore")).unwrap(), "*\n");
}

#[test]
fn a_file_changed_just_now_is_read_again() {
    let setup = Setup::new();
    setup.project.refresh().unwrap();
    let file = setup.folder.path().join("src/agent.rs");
    fs::write(&file, AGENT.replace("run_task", "run_jobs")).unwrap();
    let time = fs::metadata(&file).unwrap().modified().unwrap();
    assert_eq!(setup.project.refresh().unwrap().read, 1);
    // Same size and same time stamp: still read again, because it changed less than 2 s ago.
    fs::write(&file, AGENT.replace("run_task", "run_work")).unwrap();
    fs::File::options().write(true).open(&file).unwrap().set_modified(time).unwrap();
    assert_eq!(setup.project.refresh().unwrap().read, 1);
    assert!(setup.search(&["run_work"]).contains("run_work"));
}

#[test]
fn a_name_defined_in_many_places_is_not_related() {
    let setup = Setup::new();
    write(setup.folder.path(), "src/a.rs", "/// Reads the zebra format.\npub fn parse(text: &str) {}\n");
    write(setup.folder.path(), "src/b.rs", "pub fn parse(json: &str) {}\n");
    let found = setup.search(&["zebra"]);
    assert!(!found.contains("related"), "{found}");
}

#[test]
fn small_words_are_left_out_of_queries() {
    let setup = Setup::new();
    write(setup.folder.path(), "src/doe.rs", "fn doe_record() {}\n");
    assert_eq!(setup.search(&["what does this do"]), "Give at least one query with words or names.");
}

#[test]
fn remembering_an_unknown_folder_is_refused() {
    let setup = Setup::new();
    let error =
        setup.project.with_fresh(|index| index.remember("nope", "x").unwrap_err().to_string()).unwrap();
    assert!(error.unwrap().contains("there is no folder \"nope\""));
}

#[test]
fn ignored_and_binary_files_are_skipped() {
    let setup = Setup::new();
    write(setup.folder.path(), ".gitignore", "target/\n");
    write(setup.folder.path(), "target/debug/zebra.rs", "fn zebra() {}\n");
    fs::write(setup.folder.path().join("zebra.png"), b"\x89PNG\0\0zebra").unwrap();
    write(setup.folder.path(), "Cargo.lock", "zebra\n");

    assert!(setup.search(&["zebra"]).starts_with("search: no matches"));
    let map = setup.map();
    assert!(!map.contains("target") && !map.contains("zebra") && !map.contains("Cargo.lock"), "{map}");
}

#[test]
fn the_map_lists_folders_and_symbols() {
    let setup = Setup::new();
    let map = setup.map();
    assert!(map.contains("4 files indexed. Languages: Rust 3, Markdown 1"), "{map}");
    assert!(map.contains("src/llm/\n  client.rs 6: send\n"), "{map}");
    assert!(map.contains("src/\n  agent.rs 9: run_task, run_tools\n"), "{map}");
}

#[tokio::test]
async fn the_tools_answer_the_ai() {
    let setup = Setup::new();
    let found =
        search_tool::call(&setup.project, &json!({ "queries": ["send"], "budget": 1 })).await.unwrap();
    assert_eq!(
        hits(&found),
        ["src/llm/client.rs:1-5  pub async fn send(ai: &Ai)  // Retries when the provider is busy."]
    );

    let kept = remember::call(&setup.project, &json!({ "folder": "src/tools", "summary": "Tool output." }))
        .await
        .unwrap();

    // Through Tools, every answer ends like a bash one, so that the app reads it the same way.
    let settings = codez_backend::domain::Settings::default();
    let tools =
        Tools::new(setup.folder.path(), &settings, setup.project.clone(), Default::default()).unwrap();
    let (stop, on_output) = (CancellationToken::new(), |_: String| {});
    let control = codez_backend::tools::bash::Control { on_output: &on_output, stop: &stop };
    let call = |tool: &str, input| codez_backend::domain::ToolCall {
        id: "1".into(),
        tool: tool.into(),
        input,
        signatures: Vec::new(),
    };
    let file = setup.home.path().join("out.txt");
    let found = tools.run(&call("search", json!({ "queries": ["send"] })), &file, &control).await;
    assert!(found.starts_with("search: 1 query") && found.ends_with("[exit 0, 0.0s]"), "{found}");
    let wrong =
        tools.run(&call("remember", json!({ "folder": "nope", "summary": "x" })), &file, &control).await;
    assert!(wrong.contains("there is no folder") && wrong.ends_with("[exit 1, 0.0s]"), "{wrong}");
    assert_eq!(kept, "Kept for src/tools/. New sessions will see it in the project map.");
    let wrong = search_tool::call(&setup.project, &json!({ "query": "send" })).await;
    assert!(wrong.is_err());
}

#[tokio::test]
async fn the_map_is_frozen_for_a_session() {
    let setup = Setup::new();
    let ai = FakeAi::start(vec![anthropic("One.", &[]), anthropic("Two.", &[])]).await;
    let settings = ai.settings("claude-opus-5-5");
    let client = AiClient::new(&settings, Some("test-key".into())).unwrap();
    let tools =
        Tools::new(setup.folder.path(), &settings, setup.project.clone(), Default::default()).unwrap();
    let mut session =
        SessionStore::new(setup.home.path().join("sessions")).create(setup.folder.path()).unwrap();
    let stop = CancellationToken::new();

    session.add_user_message(Message::user("first"));
    run_task(&client, &tools, &mut session, &Vec::new, &stop, &|_| {}).await.unwrap();
    write(setup.folder.path(), "src/new.rs", "pub fn brand_new() {}\n");
    session.add_user_message(Message::user("second"));
    run_task(&client, &tools, &mut session, &Vec::new, &stop, &|_| {}).await.unwrap();

    let requests = ai.requests();
    let system = |at: usize| requests[at]["system"].to_string();
    assert!(system(0).contains("run_task, run_tools"), "{}", system(0));
    assert_eq!(system(0), system(1));
    assert!(setup.search(&["brand new"]).contains("src/new.rs"));
}

#[test]
fn notes_are_saved() {
    let setup = Setup::new();
    assert_eq!(setup.project.remember("src/llm", "Talks to the AI.").unwrap().as_deref(), Some("src/llm"));
    let again = Project::new(setup.folder.path());
    assert!(again.with_fresh(|index| map(index)).unwrap().unwrap().contains("- src/llm: Talks to the AI."));
    assert!(setup.project.remember("src", &"long ".repeat(100)).is_err());
}

#[test]
fn a_tiny_folder_is_listed_in_full() {
    let folder = tempfile::tempdir().unwrap();
    write(folder.path(), "a/b", "x\n");
    let project = Project::new(folder.path());
    assert!(project.with_fresh(|index| map(index)).unwrap().unwrap().ends_with("a/\n  b 1\n"));
}
