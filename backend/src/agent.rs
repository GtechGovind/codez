//! The main loop: ask the AI, run what it asks for, repeat until it gives a final answer.

use std::{fs, time::Instant};

use anyhow::Result;
use futures::{StreamExt, stream};
use tokio_util::sync::CancellationToken;

use crate::{
    domain::{Event, Message, ToolCall},
    files::write,
    llm::{AiClient, ErrorKind, cost_usd, without_effort},
    project::map::map,
    session::Session,
    tools::{
        Tools,
        bash::{Control, bash_path},
        team::{PARENT_NOTE, SUBCHAT_NOTE},
    },
};

const PROMPT: &str = include_str!("../prompt.md");
/// The most tool calls that run at the same time.
const AT_ONCE: usize = 4;
/// The output of a tool call that did not run.
const NOT_RUN: &str = "[stopped by the user before this command ran]";
/// The output of a tool call whose input the length limit cut off.
const CUT_OFF: &str = "[codez] Your reply was cut off by the length limit while you wrote this call, so it \
    did not run. Write it again shorter, for example a long file in several smaller steps.";

/// Messages that the user sent while the task runs, with their ids. Each call takes them away.
pub type Waiting<'a> = dyn Fn() -> Vec<(u64, Message)> + Send + Sync + 'a;

/// Works on the user's last message until the AI replies without a tool call. Returns that final answer, or
/// `None` if the task was stopped. Messages from `waiting` are added at each step, so the AI reads them
/// before it goes on; one that came with the final answer makes the task go on.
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
        let cost = cost_usd(ai.model(), reply.tokens);
        session.info.usage.add_turn(without_effort(ai.model()), reply.tokens, cost);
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
            return (CUT_OFF.to_owned(), false);
        }
        on_event(Event::ToolStarted { call: call.clone() });
        let on_output = |text| on_event(Event::ToolOutput { call_id: call.id.clone(), text });
        let control = Control { on_output: &on_output, stop };
        let output = tools.run(call, &files[index], &control).await;
        on_event(Event::ToolFinished { call_id: call.id.clone(), output: output.clone() });
        (output, true)
    };

    let mut first = 0;
    while first < calls.len() {
        let readers = calls[first..].iter().take_while(|call| Tools::is_read_only(call)).count();
        let group = first..first + readers.max(1);
        let outputs: Vec<_> = stream::iter(group.clone()).map(run).buffered(AT_ONCE).collect().await;
        for (call, (text, ran)) in calls[group.clone()].iter().zip(outputs) {
            session.info.usage.commands += u64::from(ran);
            session.transcript.push(Message::Output { call_id: call.id.clone(), text });
        }
        first = group.end;
    }
}

async fn prompt(session: &Session, tools: &Tools) -> String {
    let team = match (tools.has_team(), &session.info.parent) {
        (true, _) => format!("{PARENT_NOTE}\n\n"),
        (false, Some(_)) => format!("{SUBCHAT_NOTE}\n\n"),
        (false, None) => String::new(),
    };
    // A Windows checkout can have \r\n line ends.
    PROMPT
        .replace("\r\n", "\n")
        .replace("{team}\n", &team)
        .replace("{folder}", &bash_path(&session.info.folder))
        .replace("{transcript}", &bash_path(session.transcript.file()))
        .replace("{project}", &project_map(session, tools).await)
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
