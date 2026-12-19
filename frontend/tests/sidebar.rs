//! Story F3: find my sessions.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use codez_app::{
    actions::{UserAction, shortcut_of},
    app::{AppState, SessionState, Status, group_by_folder, next_session},
    bridge::Bridge,
    features::{
        session::home::folders,
        sidebar::{
            clock::Clock,
            cost_card::Costs,
            folders::{archived, folders_by_age},
            session_row::{dot_color, timer},
        },
    },
    theme::Colors,
};
use codez_backend::{
    Backend,
    domain::{Event, SessionDetails, SessionInfo, Usage},
    keys::Keys,
};
use tokio::runtime::Runtime;

const HOUR: u64 = 3_600_000;
/// Thursday 17 December 2026, 01:30 in a time zone one hour ahead of UTC.
const CLOCK: Clock = Clock { now_ms: 1_797_467_400_000, utc_offset_s: 3600 };

fn session(id: &str, folder: &str, hours_ago: u64) -> SessionInfo {
    SessionInfo {
        id: id.into(),
        folder: folder.into(),
        title: format!("Session {id}"),
        model: None,
        last_task: None,
        is_pinned: false,
        is_archived: false,
        parent: None,
        created_at: CLOCK.now_ms - hours_ago * HOUR,
        updated_at: CLOCK.now_ms - hours_ago * HOUR,
        usage: Usage::default(),
    }
}

fn used(hours_ago: u64, cost_usd: Option<f64>) -> SessionInfo {
    let usage = Usage { input_tokens: 1000, output_tokens: 100, cost_usd, ..Usage::default() };
    SessionInfo { usage, ..session("used", "F:/Codez", hours_ago) }
}

#[test]
fn sidebar_groups_sessions_by_folder() {
    let sessions = [
        session("1", "F:/Codez", 0),
        session("2", "F:/api", 1),
        session("3", "F:/Codez", 2),
        session("4", "F:/api", 3),
        session("5", "F:/api", 4),
        session("6", "F:/site", 5),
        session("7", "F:/api", 6),
        session("8", "F:/Codez", 7),
        session("9", "F:/api", 8),
    ];
    let groups = group_by_folder(&sessions);

    let folders: Vec<&Path> = groups.iter().map(|group| group.path).collect();
    assert_eq!(folders, ["F:/Codez", "F:/api", "F:/site"].map(Path::new));
    let ids =
        |group: usize| groups[group].sessions.iter().map(|session| session.id.as_str()).collect::<String>();
    assert_eq!([ids(0), ids(1), ids(2)], ["138", "24579", "6"], "newest first");
    assert_eq!(next_session(&sessions, Some("8"), 1), Some("2"), "the next session follows the same order");
}

#[test]
fn pinned_sessions_are_first_in_their_folder() {
    let mut sessions = [session("1", "F:/Codez", 0), session("2", "F:/api", 1), session("3", "F:/Codez", 2)];
    sessions[2].is_pinned = true;

    let groups = group_by_folder(&sessions);
    let ids: Vec<_> = groups[0].sessions.iter().map(|session| session.id.as_str()).collect();
    assert_eq!(ids, ["3", "1"]);
    assert_eq!(groups[0].path, Path::new("F:/Codez"), "the folders keep their order");
    assert_eq!(next_session(&sessions, None, 1), Some("3"), "the first one on screen");
    assert_eq!(next_session(&sessions, Some("3"), 1), Some("1"));
}

#[test]
fn archived_sessions_are_apart() {
    let mut sessions = [session("1", "F:/Codez", 0), session("2", "F:/api", 1), session("3", "F:/Codez", 2)];
    sessions[0].is_archived = true;
    sessions[1].is_archived = true;

    let groups = group_by_folder(&sessions);
    assert_eq!(groups.len(), 1, "a folder with only archived sessions is not in the list");
    assert_eq!(groups[0].sessions, [&sessions[2]]);
    assert_eq!(archived(&sessions), [&sessions[0], &sessions[1]]);
    assert_eq!(next_session(&sessions, Some("3"), 1), None, "the keys pass the archive by");
}

#[test]
fn status_dot_follows_the_task() {
    let colors = Colors::light();
    let info = session("1", "F:/Codez", 0);
    let mut session = SessionState::new(SessionDetails { info, messages: vec![] }, Default::default());
    let now = Instant::now();
    assert_eq!(dot_color(session.status(), &colors), None, "a ring");

    session.start(&"Add retry".into(), now);
    assert_eq!(session.status(), Status::Working { since: now });
    assert_eq!(dot_color(session.status(), &colors), Some(colors.working));

    session.apply(Event::Done { text: String::new() }, now);
    assert_eq!(dot_color(session.status(), &colors), Some(colors.done));

    session.start(&"Again".into(), now);
    session.apply(Event::Failed { message: "HTTP 500".into() }, now);
    assert_eq!(dot_color(session.status(), &colors), Some(colors.stop));
}

#[test]
fn main_key_n_starts_a_session() {
    assert_eq!(shortcut_of(UserAction::NewSession).map(|shortcut| shortcut.binding), Some("secondary-n"));

    let (home, tokio) = (tempfile::tempdir().unwrap(), Runtime::new().unwrap());
    let backend = Backend::new(home.path(), Keys::new("codez-test-sidebar"));
    let mut app = AppState::new(home.path().into(), Bridge::new(backend, tokio.handle().clone()));
    app.sessions = vec![session("1", "F:/Codez", 0), session("2", "F:/api", 1)];
    app.current = Some("2".into());
    assert_eq!(app.folder(), Some(Path::new("F:/api")), "the new session gets the folder of the current one");
}

#[test]
fn a_new_folder_does_not_change_the_colour_of_the_others() {
    let mut sessions =
        vec![session("1", "F:/Codez", 5), session("2", "F:/api", 9), session("3", "F:/api", 0)];
    assert_eq!(folders_by_age(&sessions), [Path::new("F:/api"), Path::new("F:/Codez")]);
    sessions.insert(0, session("4", "F:/new", 0));
    assert_eq!(folders_by_age(&sessions)[..2], [Path::new("F:/api"), Path::new("F:/Codez")]);
}

#[test]
fn home_shows_the_current_folder_among_its_tabs() {
    let names = ["a", "b", "c", "d", "e"];
    let sessions: Vec<_> = names.iter().zip(0..).map(|(name, hours)| session(name, name, hours)).collect();
    let groups = group_by_folder(&sessions);
    let shown = |current: Option<&str>| {
        let folders = folders(&groups, current.map(Path::new));
        folders.iter().map(|folder| folder.path.display().to_string()).collect::<String>()
    };
    assert_eq!(shown(None), "abcde");
    assert_eq!(shown(Some("b")), "abcde", "it is a tab already");
    assert_eq!(shown(Some("e")), "eabcd");
    assert_eq!(shown(Some("new")), "newabcde", "it has no session yet");
}

#[test]
fn cost_card_sums_today() {
    let sessions = [
        used(0, Some(1.25)),
        used(1, Some(0.5)),
        used(1, None),
        used(2, Some(3.0)),
        used(26, Some(2.0)),
        used(6 * 24, Some(0.75)),
        used(7 * 24, Some(100.0)),
    ];
    let costs = Costs::of(&sessions, CLOCK);
    assert_eq!(costs.today(), 1.75, "2 hours ago was yesterday in local time");
    assert_eq!(costs.per_day, [0.75, 0.0, 0.0, 0.0, 2.0, 3.0, 1.75]);
}

#[test]
fn times_are_short() {
    let age = |hours_ago| CLOCK.age(CLOCK.now_ms - hours_ago * HOUR);
    assert_eq!(age(0), "now");
    assert_eq!(CLOCK.age(CLOCK.now_ms - 42 * 60_000), "42m");
    assert_eq!(age(1), "1h");
    assert_eq!(age(3 * 24), "Mon");
    assert_eq!(age(7 * 24), "Dec 10");
    assert_eq!(age(292 * 24), "Feb 28");
    assert_eq!(timer(Duration::from_secs(41)), "0:41");
    assert_eq!(timer(Duration::from_secs(754)), "12:34");
}

#[test]
fn subchats_follow_their_parent() {
    let subchat = |id: &str, parent: &str, hours_ago: u64| SessionInfo {
        parent: Some(parent.into()),
        ..session(id, "F:/Codez", hours_ago)
    };
    let sessions = [
        subchat("a", "3", 0),
        session("1", "F:/Codez", 1),
        subchat("b", "3", 2),
        session("3", "F:/Codez", 3),
        subchat("c", "gone", 4),
    ];
    let groups = group_by_folder(&sessions);
    let ids: String = groups[0].sessions.iter().map(|session| session.id.as_str()).collect();
    assert_eq!(
        ids, "13abc",
        "each subchat after its parent, newest first; without its parent it stays apart"
    );
    assert!(groups[0].is_subchat(&sessions[0]));
    assert!(!groups[0].is_subchat(&sessions[4]));
}
