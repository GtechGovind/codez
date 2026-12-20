Ask a question and wait for the answer. Use it instead of guessing when a wrong guess costs more than the question: a choice of behaviour, of scope, or of what the user wants.

- `question`: one clear question.
- `context`: what you already checked, with `path:line`, so the answer does not repeat it.
- `options`: up to 6 answers `{label, detail?}`. `suggested` is the index of the one you would pick; always give one. `multi: true` lets several be picked.
- `risky: true` when the answer may delete, push, publish or widen the scope. A risky question waits for its answer however long it takes.
- A safe question (not risky, with a suggested answer) takes its suggestion after 30 minutes. The answer says so; go on with it.
- At the top level the user answers on a card in the chat. In a subchat your lead answers.
- A lead who passes on a subchat's question sets `from` to who asked first, such as "SDE · T3 picker".

It returns `Answer: …`. Record an answer that decides something with `plan decide`.
