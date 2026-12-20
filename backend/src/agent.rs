//! The main loop: ask the AI, run what it asks for, repeat until it gives a final answer.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

use anyhow::Result;
use futures::{StreamExt, stream};
use tokio_util::sync::CancellationToken;

use crate::{
    catalog,
    domain::{Event, Message, Question, ToolCall},
    files::write,
    llm::{AiClient, ErrorKind, without_effort},
    project::map::map,
    session::{PLAN, Session},
    tools::{
        Tools,
        bash::{Control, bash_path},
        team::SUBCHAT_NOTE,
    },
};

/// The rules for every turn. What only some tasks need is in the skills of the [`catalog`].
const PROMPT: &str = include_str!("../prompts/system_prompt.md");
/// The most tool calls that run at the same time.
const AT_ONCE: usize = 4;
/// The output of a tool call that did not run.
const NOT_RUN: &str = "[stopped by the user before this command ran]";
/// The output of a tool call that was cut short by an internal error of Codez.
pub const FAILED: &str = "[codez] This command did not finish, because Codez hit an internal error.";
/// The output of a tool call whose input the length limit cut off.
const CUT_OFF: &str = "[codez] Your reply was cut off by the length limit while you wrote this call, so it \
    did not run. Write it again shorter, for example a long file in several smaller steps.";

/// The output of a second question in one reply: the user's next message can only answer one.
const ONE_QUESTION: &str =
    "The tool could not run: one question at a time. Ask this one after the answer.\n[exit 1, 0.0s]";

/// Messages that the user sent while the task runs, with their ids. Each call takes them away.
pub type Waiting<'a> = dyn Fn() -> Vec<(u64, Message)> + Send + Sync + 'a;

/// Works on the user's last message until the AI replies without a tool call, or asks the user. Returns that
/// final answer or question, or `None` if the task was stopped. Messages from `waiting` are added at each
/// step, so the AI reads them before it goes on; one that came with the final answer makes the task go on.
///
/// The caller adds the user's message first, and saves the session after it, whatever the result is.
pub async fn run_task(
    ai: &AiClient,
    tools: &Tools,
    session: &mut Session,
    waiting: &Waiting<'_>,
    stop: &CancellationToken,
    on_event: &(dyn Fn(Event) + Send + Sync),
) -> Result<Option<String>> {
    let prompt = prompt(session, tools).await;
    let specs = tools.specs();

    // Messages that came with the final answer, so the task goes on.
    let mut held = Vec::new();
    loop {
        let turn_started = Instant::now();

        // 1. Save. This also takes in an edit of the transcript file. Messages that wait come after it, so
        //    that going back from a refused edit keeps them.
        answer_open_calls(session, NOT_RUN);
        session.save()?;
        take_in(session, std::mem::take(&mut held).into_iter().chain(waiting()).collect(), on_event);

        // 2. Ask the AI.
        let reply = tokio::select! {
            reply = ai.send(&prompt, session.transcript.messages(), &specs, on_event) => reply,
            () = stop.cancelled() => return Ok(None),
        };
        let reply = match reply {
            Ok(reply) => reply,
            Err(error) if error.kind == ErrorKind::Refused && session.transcript.is_on_trial() => {
                session.transcript.restore(&error.to_string())?;
                continue;
            }
            Err(error) => return Err(error.into()),
        };
        session.transcript.accept();
        session.info.usage.add_turn(without_effort(ai.model()), reply.tokens, reply.cost_usd);
        session.transcript.push(Message::Assistant(reply.message.clone()));

        // 3. Run the tools it asked for.
        run_tools(tools, session, &reply.message.tool_calls, reply.cut_off, stop, on_event).await;
        session.info.usage.seconds += turn_started.elapsed().as_secs_f64();
        on_event(Event::UsageUpdated { usage: session.info.usage.clone() });

        // 4. No tools and a complete reply: this is the final answer.
        if reply.message.tool_calls.is_empty() && !reply.cut_off {
            held = waiting();
            if !held.is_empty() {
                continue;
            }
            return Ok(Some(reply.message.text));
        }
        if reply.cut_off {
            session.transcript.add_note("[codez] Your reply was cut off by the length limit. Continue.");
        }
        session.transcript.add_note(&session.info.usage.status_line());
        if stop.is_cancelled() {
            return Ok(None);
        }

        // 5. A question for the user: their answer goes on from here. A message that already waits may be it.
        if let Some(question) = Question::open_in(session.transcript.messages()) {
            held = waiting();
            if held.is_empty() {
                return Ok(Some(question.question));
            }
        }
    }
}

/// Adds messages that the user sent while the task runs to the transcript, and tells the app.
fn take_in(session: &mut Session, messages: Vec<(u64, Message)>, on_event: &(dyn Fn(Event) + Send + Sync)) {
    if messages.is_empty() {
        return;
    }
    let ids = messages.iter().map(|(id, _)| *id).collect();
    for (_, message) in messages {
        session.add_user_message(message);
    }
    on_event(Event::MessagesRead { ids });
}

/// Runs the tool calls and adds their outputs to the transcript, in the order of the calls.
///
/// Calls that only read and come one after the other run at the same time, at most [`AT_ONCE`]. Every
/// other call runs alone, after the ones before it. A stop ends the running ones, and the ones that did not
/// start get a note, because providers refuse a call without an output.
async fn run_tools(
    tools: &Tools,
    session: &mut Session,
    calls: &[ToolCall],
    cut_off: bool,
    stop: &CancellationToken,
    on_event: &(dyn Fn(Event) + Send + Sync),
) {
    let files = &session.output_files(calls.len());
    // The output, and whether the call ran.
    let run = move |index: usize| async move {
        let call = &calls[index];
        // Only the last call can be cut off, and its input is then not an object.
        let is_cut = cut_off && index + 1 == calls.len() && call.input.get("invalid").is_some();
        if stop.is_cancelled() {
            return (NOT_RUN.to_owned(), false);
        }
        if is_cut {
            // Shown as a finished command, so that the line of the call that was being written ends.
            on_event(Event::ToolStarted { call: call.clone() });
            on_event(Event::ToolFinished { call_id: call.id.clone(), output: CUT_OFF.to_owned() });
            return (CUT_OFF.to_owned(), false);
        }
        on_event(Event::ToolStarted { call: call.clone() });
        let on_output = |text| on_event(Event::ToolOutput { call_id: call.id.clone(), text });
        let control = Control { on_output: &on_output, stop };
        let asks = |call: &ToolCall| call.tool == Question::TOOL && Question::of(call).is_ok();
        let output = match asks(call) && calls[..index].iter().any(asks) {
            true => ONE_QUESTION.to_owned(),
            false => tools.run(call, &files[index], &control).await,
        };
        on_event(Event::ToolFinished { call_id: call.id.clone(), output: output.clone() });
        (output, true)
    };

    let mut first = 0;
    while first < calls.len() {
        let readers = calls[first..].iter().take_while(|call| Tools::is_read_only(call)).count();
        let group = first..first + readers.max(1);
        let outputs: Vec<_> = stream::iter(group.clone()).map(run).buffered(AT_ONCE).collect().await;
        for (call, (text, ran)) in calls[group.clone()].iter().zip(outputs) {
            session.info.usage.commands += u64::from(ran && call.tool != Question::TOOL);
            session.transcript.push(Message::Output { call_id: call.id.clone(), text });
        }
        first = group.end;
    }
}

/// Gives every call of the last assistant message that has no output yet the output `note`, if the
/// transcript ends with that message and its outputs. Providers refuse a call without an output, so a task
/// that failed while its tools ran would block every later request.
pub fn answer_open_calls(session: &mut Session, note: &str) {
    let messages = session.transcript.messages();
    let Some(start) = messages.iter().rposition(|message| !matches!(message, Message::Output { .. })) else {
        return;
    };
    let Message::Assistant(assistant) = &messages[start] else { return };
    let answered: Vec<&str> = messages[start + 1..]
        .iter()
        .filter_map(|message| match message {
            Message::Output { call_id, .. } => Some(call_id.as_str()),
            _ => None,
        })
        .collect();
    let open: Vec<String> = assistant
        .tool_calls
        .iter()
        .map(|call| call.id.clone())
        .filter(|id| !answered.contains(&id.as_str()))
        .collect();
    for call_id in open {
        session.transcript.push(Message::Output { call_id, text: note.to_owned() });
    }
}

async fn prompt(session: &Session, tools: &Tools) -> String {
    // How to lead subchats is in the description of the `agent` tool, which only a parent has.
    let team = match &session.info.parent {
        Some(_) => format!("{SUBCHAT_NOTE}\n\n"),
        None => String::new(),
    };
    let home = home_of(session);
    // A subchat works by the plan of its parent.
    let plan = match &session.info.parent {
        Some(parent) => home.join("sessions").join(parent).join(PLAN),
        None => session.plan_file(),
    };
    // Without the files, the list still shows, and reading a skill fails with a clear error.
    drop(catalog::install(&home));
    let catalog = catalog::list(&home, &session.info.folder);
    // A Windows checkout can have \r\n line ends.
    PROMPT
        .replace("\r\n", "\n")
        .replace("{team}", &team)
        .replace("{folder}", &bash_path(&session.info.folder))
        .replace("{transcript}", &bash_path(session.transcript.file()))
        .replace("{plan}", &bash_path(&plan))
        .replace("{catalog}", &catalog)
        .replace("{project}", &project_map(session, tools).await)
}

/// The folder of Codez's settings and sessions: a session's files are in `<home>/sessions/<id>`.
fn home_of(session: &Session) -> PathBuf {
    let file = session.map_file();
    let home = file.parent().and_then(Path::parent).and_then(Path::parent);
    home.map(Path::to_path_buf).unwrap_or_default()
}

/// Made at the first task of a session and then kept. If the index is not ready, the next task tries again.
async fn project_map(session: &Session, tools: &Tools) -> String {
    let file = session.map_file();
    if let Ok(map) = fs::read_to_string(&file) {
        return map;
    }
    let project = tools.project().clone();
    let made = tokio::task::spawn_blocking(move || project.with_fresh(|index| map(index))).await;
    match made {
        Ok(Ok(Some(map))) => {
            // Without the file, the next task makes the map again. That only costs the cache.
            drop(write(&file, &map));
            map
        }
        Ok(Ok(None)) => {
            "The project index is still being built, so there is no map yet. Use grep for now.".into()
        }
        Ok(Err(error)) => format!("The project index could not be read: {error:#}. Use grep."),
        Err(error) => format!("The project index could not be read: {error}. Use grep."),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{domain::AssistantMessage, session::SessionStore};

    fn call(id: &str) -> ToolCall {
        ToolCall { id: id.into(), tool: "bash".into(), input: json!({}), signatures: Vec::new() }
    }

    #[test]
    fn the_system_prompt_stays_small() {
        // About 4 letters a token. What only some tasks need goes into a skill of the catalog instead.
        let tokens = PROMPT.len() / 4;
        assert!(tokens < 800, "the system prompt has about {tokens} tokens: move a part into a skill");
        for part in ["{folder}", "{team}#", "{catalog}", "{project}", "{transcript}", "{plan}"] {
            assert!(PROMPT.contains(part), "{part} is missing");
        }
    }

    #[test]
    fn calls_without_an_output_get_the_note() {
        let home = tempfile::tempdir().unwrap();
        let mut session = SessionStore::new(home.path().join("sessions")).create(home.path()).unwrap();
        let calls = vec![call("a"), call("b"), call("c")];
        let assistant = AssistantMessage {
            model: "m".into(),
            text: String::new(),
            tool_calls: calls,
            reasoning: Vec::new(),
        };
        session.transcript.push(Message::user("go"));
        session.transcript.push(Message::Assistant(assistant));
        session.transcript.push(Message::Output { call_id: "a".into(), text: "done".into() });
        answer_open_calls(&mut session, FAILED);
        answer_open_calls(&mut session, FAILED);
        let outputs: Vec<_> = session.transcript.messages()[2..]
            .iter()
            .map(|message| match message {
                Message::Output { call_id, text } => (call_id.as_str(), text.as_str()),
                other => panic!("not an output: {other:?}"),
            })
            .collect();
        assert_eq!(outputs, [("a", "done"), ("b", FAILED), ("c", FAILED)]);
    }
}
