//! The `ask` tool: a question that waits for its answer. At the top level the user answers on a card; in a
//! subchat the lead answers with `agent answer`. See `.context/pipeline.md`.

use std::time::Duration;

use anyhow::Result;
use serde_json::{Value, json};
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;

use super::{Pipeline, ToolSpec};
use crate::{
    domain::{Event, OpenQuestion, Question},
    questions::{Reply, now_ms},
};

/// How long a safe question waits before it takes its suggested answer.
pub const FALLBACK_AFTER: Duration = Duration::from_secs(30 * 60);

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "ask",
        description: include_str!("../../prompts/ask_tool.md"),
        input: json!({
            "type": "object",
            "properties": {
                "question": { "type": "string" },
                "context": { "type": "string" },
                "options": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": { "label": { "type": "string" }, "detail": { "type": "string" } },
                        "required": ["label"],
                        "additionalProperties": false
                    }
                },
                "multi": { "type": "boolean" },
                "suggested": { "type": "integer", "description": "The index of the option you suggest" },
                "risky": { "type": "boolean" },
                "from": { "type": "string" }
            },
            "required": ["question"],
            "additionalProperties": false
        }),
    }
}

/// Asks, and waits for the answer, the stop of the task, or the timeout of a safe question.
pub async fn call(
    pipeline: &Pipeline,
    call_id: &str,
    input: &Value,
    stop: &CancellationToken,
) -> Result<String> {
    let question = Question::from_input(input)?;
    let fallback = question.fallback().map(str::to_owned);
    let asked_at = now_ms();
    let wait = fallback.as_ref().map(|_| pipeline.fallback_after);
    let times_out_at = wait.map(|wait| asked_at + wait.as_millis() as u64);
    let open = OpenQuestion {
        id: call_id.into(),
        session_id: pipeline.session_id.clone(),
        question,
        asked_at,
        times_out_at,
    };
    let mut reply = pipeline.questions.ask(open.clone(), false);
    pipeline.send(Event::QuestionAsked { question: Box::new(open) });

    let timeout = async {
        match wait {
            Some(wait) => sleep(wait).await,
            None => std::future::pending().await,
        }
    };
    let (answer, is_fallback) = tokio::select! {
        reply = &mut reply => (reply_text(reply.ok()), false),
        () = stop.cancelled() => {
            pipeline.questions.remove(call_id);
            return Ok("[codez] Stopped by the user before an answer came.".into());
        }
        () = timeout => match pipeline.questions.remove(call_id) {
            true => (fallback.unwrap_or_default(), true),
            // Answered at the same moment.
            false => (reply_text(reply.await.ok()), false),
        },
    };
    pipeline.send(Event::QuestionAnswered { id: call_id.into(), answer: answer.clone() });
    Ok(match is_fallback {
        true => format!(
            "Answer: {answer}\n[codez] Nobody answered in time, so this is your suggested answer. Go on with it."
        ),
        false => format!("Answer: {answer}"),
    })
}

fn reply_text(reply: Option<Reply>) -> String {
    match reply {
        Some(Reply::Text(text)) => text,
        Some(Reply::Approved) => "Approved.".into(),
        None => "[codez] The question was dropped without an answer.".into(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::tools::tests::pipeline;

    #[tokio::test]
    async fn the_answer_comes_back() {
        let (pipeline, mut events, _folder) = pipeline("s1", Duration::from_secs(60));
        let input =
            json!({"question": "Which?", "options": [{"label": "A"}, {"label": "B"}], "suggested": 0});
        let asking = {
            let pipeline = pipeline.clone();
            tokio::spawn(async move { call(&pipeline, "q1", &input, &CancellationToken::new()).await })
        };
        let Some(Event::QuestionAsked { question }) = events.recv().await else { panic!("no question") };
        assert!(question.times_out_at.is_some());
        assert!(pipeline.questions.answer(&["s1".into()], "q1", Reply::Text("B".into())));
        assert_eq!(asking.await.unwrap().unwrap(), "Answer: B");
        assert_eq!(
            events.recv().await,
            Some(Event::QuestionAnswered { id: "q1".into(), answer: "B".into() })
        );
    }

    #[tokio::test]
    async fn a_safe_question_takes_its_suggestion_after_the_timeout() {
        let (pipeline, mut events, _folder) = pipeline("s1", Duration::from_millis(50));
        let input =
            json!({"question": "Which?", "options": [{"label": "A"}, {"label": "B"}], "suggested": 1});
        let text = call(&pipeline, "q1", &input, &CancellationToken::new()).await.unwrap();
        assert!(text.starts_with("Answer: B\n[codez] Nobody answered in time"), "{text}");
        assert!(!pipeline.questions.is_open("q1"));
        events.recv().await;
        assert_eq!(
            events.recv().await,
            Some(Event::QuestionAnswered { id: "q1".into(), answer: "B".into() })
        );
    }

    #[tokio::test]
    async fn a_risky_question_waits_until_the_stop() {
        let (pipeline, _events, _folder) = pipeline("s1", Duration::from_millis(10));
        let input =
            json!({"question": "Delete?", "options": [{"label": "Yes"}], "suggested": 0, "risky": true});
        let stop = CancellationToken::new();
        let asking = {
            let (pipeline, stop) = (pipeline.clone(), stop.clone());
            tokio::spawn(async move { call(&pipeline, "q1", &input, &stop).await })
        };
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(pipeline.questions.is_open("q1"), "a risky question never times out");
        stop.cancel();
        assert!(asking.await.unwrap().unwrap().contains("Stopped"));
        assert!(!pipeline.questions.is_open("q1"));
    }
}
