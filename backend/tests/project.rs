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
    project::{PROJECT_KEY, Project, Refreshed, map::map, search::search},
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

    let index = folder.path().join(".codez/index.db");
    let symbols = |name: &str| -> i64 {
        let Ok(db) = rusqlite::Connection::open(&index) else { return 0 };
        db.query_row("SELECT count(*) FROM chunks WHERE name = ?1", [name], |row| row.get(0)).unwrap_or(0)
    };
    for _ in 0..100 {
        if symbols("main") > 0 {
            break;
        }
        sleep(Duration::from_millis(50));
    }
    assert_eq!(symbols("main"), 1);
    let stored = fs::read(&index).unwrap();
    let secret = b"only-a-test";
    assert!(!stored.windows(secret.len()).any(|part| part == secret), "a secret never goes into the index");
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
    assert_eq!(setup.project.remember("project", "The whole thing.").unwrap().as_deref(), Some(PROJECT_KEY));
    assert_eq!(setup.project.remember("./project", "Only the folder.").unwrap().as_deref(), Some("project"));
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
    // Not a database: SQLite takes a very short file for an empty one, so this is a page long.
    let damaged = "damaged ".repeat(512);
    fs::write(&file, &damaged).unwrap();
    assert_eq!(setup.project.refresh().unwrap().read, 4);
    assert_eq!(fs::read_to_string(file.with_extension("db.bad")).unwrap(), damaged);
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
    assert_eq!(project.index_file(), folder.path().join(".codez/index.db"));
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

#[test]
fn a_document_that_names_the_file_of_a_hit_is_related() {
    let setup = Setup::new();
    write(
        setup.folder.path(),
        "docs/design.md",
        "# Design\n\n## Providers\n\nThe calls are in `src/llm/client.rs:2`.\n",
    );
    let found = setup.search(&["RETRY_WAITS"]);
    let related = "docs/design.md:3-5  ## Providers  (related: names client.rs)";
    assert!(hits(&found).contains(&related), "{found}");
}

#[test]
fn imports_and_named_files_are_kept_as_edges() {
    let setup = Setup::new();
    write(
        setup.folder.path(),
        "src/lib.rs",
        "pub mod agent;\nmod llm;\nuse crate::tools::output::record_output;\n",
    );
    write(setup.folder.path(), "src/llm/mod.rs", "pub mod client;\n");
    write(setup.folder.path(), "src/tools/mod.rs", "pub mod output;\n");
    write(setup.folder.path(), "README.md", "# Demo\n\nStart with src/agent.rs.\n");
    setup.project.refresh().unwrap();

    let db = rusqlite::Connection::open(setup.project.index_file()).unwrap();
    let mut query =
        db.prepare("SELECT from_path, kind, to_path FROM edges ORDER BY from_path, to_path").unwrap();
    let edges: Vec<String> = query
        .query_map([], |row| {
            Ok(format!(
                "{} {} {}",
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?
            ))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        edges,
        [
            "README.md mention src/agent.rs",
            "src/lib.rs import src/agent.rs",
            "src/lib.rs import src/llm/mod.rs",
            "src/lib.rs import src/tools/output.rs",
            "src/llm/mod.rs import src/llm/client.rs",
            "src/tools/mod.rs import src/tools/output.rs",
        ]
    );
    // The same edges come back from the stored index.
    let again = Project::new(setup.folder.path());
    assert_eq!(again.with_fresh(|index| index.edges().len()).unwrap(), Some(6));
}

#[test]
fn a_doc_comment_that_says_it_ranks_first() {
    let setup = Setup::new();
    write(
        setup.folder.path(),
        "src/a.rs",
        "/// Backs off while the server is overloaded.\nfn pause(ms: u64) {\n    sleep(ms);\n    count();\n}\n",
    );
    write(setup.folder.path(), "src/b.rs", "fn other() {\n    log(\"overloaded\");\n}\n");
    let found = setup.search(&["overloaded"]);
    assert!(hits(&found)[0].starts_with("src/a.rs"), "{found}");
}

#[test]
fn a_folder_note_lifts_its_matching_code() {
    let setup = Setup::new();
    write(setup.folder.path(), "src/net/pool.rs", "fn connect() {\n    open_socket();\n}\n");
    write(setup.folder.path(), "src/db/pool.rs", "fn connect() {\n    open_socket();\n}\n");
    // Without the note, `src/db` comes first: the same score, and it sorts first.
    setup.project.remember("src/net", "Connects to the network.").unwrap();
    let found = setup.search(&["connect network"]);
    assert!(hits(&found)[0].starts_with("src/net/pool.rs"), "{found}");
}

/// A Word file with a heading and a paragraph.
fn docx(heading: &str, body: &str) -> Vec<u8> {
    use std::io::Write;
    let xml = format!(
        r#"<?xml version="1.0"?><w:document><w:body><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>{heading}</w:t></w:r></w:p><w:p><w:r><w:t>{body}</w:t></w:r></w:p></w:body></w:document>"#
    );
    let mut file = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    file.start_file("word/document.xml", options).unwrap();
    file.write_all(xml.as_bytes()).unwrap();
    file.finish().unwrap().into_inner()
}

/// A PDF with one line of text on each page.
fn pdf(pages: &[&str]) -> Vec<u8> {
    let count = pages.len();
    let font = 3 + 2 * count;
    let kids: Vec<String> = (0..count).map(|at| format!("{} 0 R", 3 + 2 * at)).collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Kids [{}] /Count {count} >>", kids.join(" ")),
    ];
    for (at, text) in pages.iter().enumerate() {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents {} 0 R /Resources << /Font << /F1 {font} 0 R >> >> >>",
            4 + 2 * at
        ));
        let stream = format!("BT /F1 12 Tf 20 200 Td ({text}) Tj ET");
        objects.push(format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()));
    }
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into());
    let mut out = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (at, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.push_str(&format!("{} 0 obj\n{object}\nendobj\n", at + 1));
    }
    let xref = out.len();
    out.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1));
    for offset in offsets {
        out.push_str(&format!("{offset:010} 00000 n \n"));
    }
    out.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    ));
    out.into_bytes()
}

fn write_bytes(folder: &Path, path: &str, bytes: &[u8]) {
    let file = folder.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, bytes).unwrap();
    let old = SystemTime::now() - Duration::from_secs(60);
    fs::File::options().write(true).open(&file).unwrap().set_modified(old).unwrap();
}

#[test]
fn documents_are_found_and_read_as_text() {
    let setup = Setup::new();
    write_bytes(
        setup.folder.path(),
        "specs/api.pdf",
        &pdf(&["Introduction", "Clients back off exponentially"]),
    );
    write_bytes(setup.folder.path(), "specs/plan.docx", &docx("Rollout", "Ship the quota dashboard first"));

    let found = setup.search(&["exponentially"]);
    let hit =
        hits(&found).into_iter().find(|hit| hit.contains("api.pdf")).unwrap_or_else(|| panic!("{found}"));
    assert!(hit.starts_with(".codez/docs/specs/api.pdf.md:") && hit.contains("## Page 2"), "{found}");
    let text = fs::read_to_string(setup.folder.path().join(".codez/docs/specs/api.pdf.md")).unwrap();
    assert!(text.contains("## Page 2") && text.contains("exponentially"), "{text}");

    assert!(hit.ends_with("\"Clients back off exponentially\""), "the matching line is quoted: {found}");

    let found = setup.search(&["quota dashboard"]);
    assert!(found.contains(".codez/docs/specs/plan.docx.md:1-") && found.contains("# Rollout"), "{found}");

    // A removed document takes its text with it.
    fs::remove_file(setup.folder.path().join("specs/plan.docx")).unwrap();
    setup.project.refresh().unwrap();
    assert!(!setup.folder.path().join(".codez/docs/specs/plan.docx.md").exists());
}

#[test]
fn library_folders_outside_the_project_are_searched() {
    let setup = Setup::new();
    let shared = tempfile::tempdir().unwrap();
    write(shared.path(), "Handbook/oncall.md", "# On call\n\nPage the owner of the failing zebra service.\n");
    write_bytes(shared.path(), "Handbook/policy.docx", &docx("Zebra policy", "Zebras are reviewed weekly"));
    let list = format!("# Shared documents\n{}\n/no/such/folder\n", shared.path().join("Handbook").display());
    write(setup.folder.path(), ".codez/library.txt", &list);

    let found = setup.search(&["zebra"]);
    let full = shared.path().join("Handbook/oncall.md").display().to_string();
    // With `/` on Windows too, because the agent reads it in bash.
    let full = if cfg!(windows) { full.replace('\\', "/") } else { full };
    assert!(found.contains(&format!("{full}:1-3")), "{found}");
    assert!(found.contains(".codez/docs/@Handbook/policy.docx.md:1-"), "{found}");
    assert!(found.contains("@Handbook/"), "grouped under the library: {found}");
}
