//! Use the agent in a terminal, until there is a window. It works in the current folder.
//!
//! ```text
//! cargo run --example chat                      # the model from the settings
//! cargo run --example chat -- gpt-6-sol         # another model, also saved in the settings
//! ```
//!
//! The key comes from the credential store, or from a variable such as `ANTHROPIC_API_KEY`.
//! Press Ctrl+C to stop a running task, or to leave when none is running.

use std::{
    env,
    io::{BufRead, Write, stdin, stdout},
    thread,
};

use anyhow::Result;
use codez_backend::{Backend, domain::Event, keys::Keys};
use tokio::{
    signal::ctrl_c,
    sync::mpsc::{UnboundedReceiver, unbounded_channel},
};

#[tokio::main]
async fn main() -> Result<()> {
    let backend = Backend::new(&Backend::default_home()?, Keys::new("codez"));
    if let Some(model) = env::args().nth(1) {
        let mut settings = backend.settings()?;
        settings.model = model;
        backend.save_settings(&settings)?;
    }
    let session = backend.create_session(&env::current_dir()?)?;
    println!("Session {} with {}", session.id, backend.settings()?.model);

    let mut lines = typed_lines();
    loop {
        print!("\n> ");
        stdout().flush()?;
        // Once Ctrl+C is watched, it no longer ends the program, so it is watched here too.
        let text = tokio::select! {
            line = lines.recv() => line,
            _ = ctrl_c() => None,
        };
        let Some(text) = text else { return Ok(()) };
        if text.trim().is_empty() {
            continue;
        }
        match backend.send(&session.id, text.as_str()) {
            Ok(events) => show(&backend, &session.id, events).await?,
            Err(error) => println!("{error:#}"),
        }
    }
}

/// The lines that the user types. Read on a thread of their own, so that Ctrl+C can be watched meanwhile.
fn typed_lines() -> UnboundedReceiver<String> {
    let (sender, receiver) = unbounded_channel();
    thread::spawn(move || {
        for line in stdin().lock().lines() {
            let Ok(line) = line else { return };
            if sender.send(line).is_err() {
                return;
            }
        }
    });
    receiver
}

/// Prints the events of one task.
async fn show(backend: &Backend, session_id: &str, mut events: UnboundedReceiver<Event>) -> Result<()> {
    loop {
        let event = tokio::select! {
            event = events.recv() => event,
            _ = ctrl_c() => {
                backend.stop(session_id);
                continue;
            }
        };
        match event {
            None => return Ok(()),
            Some(Event::Text { text }) => print!("{text}"),
            Some(Event::Retrying { reason, wait_s }) => println!("\n[trying again in {wait_s}s: {reason}]"),
            Some(Event::WritingCommand { .. } | Event::ToolOutput { .. } | Event::MessagesRead { .. }) => {}
            Some(Event::ToolStarted { call }) => {
                println!("\n$ {}", call.input["command"].as_str().unwrap_or("?"));
            }
            Some(Event::ToolFinished { output, .. }) => println!("{output}"),
            Some(Event::UsageUpdated { usage }) => println!("\n{}", usage.status_line()),
            Some(Event::Done { .. }) => {}
            Some(Event::Stopped) => println!("\n[stopped]"),
            Some(Event::Failed { message }) => println!("\n[failed] {message}"),
            Some(Event::SubchatStarted { details, .. }) => println!("\n[subchat {}]", details.info.title),
            Some(Event::Subchat { .. }) => {}
            Some(Event::PlanUpdated { plan }) => println!("\n[plan v{}]", plan.version),
            Some(Event::QuestionAsked { question }) => {
                println!("\n[question] {}", question.question.question)
            }
            Some(Event::QuestionAnswered { answer, .. }) => println!("\n[answer] {answer}"),
        }
        stdout().flush()?;
    }
}
