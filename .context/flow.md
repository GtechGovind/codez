# The flow of one task

Every step and branch of one task, from the key press in the composer to the last event in the window. The
diagrams name the function that does each step, so you can open it. Read them in order: the window starts the
task (1), the backend prepares it (2), the agent loop runs turns (3) and asks the AI (4), the tools run (5), and
the window shows each event (6).

## 1. From the composer to a started task (window)

`frontend/src/features/session/composer.rs`, `frontend/src/app.rs`, `frontend/src/bridge.rs`

```mermaid
flowchart TD
  K["Enter in the composer<br/>Composer::send"] --> AS["AppState::send"]
  STOPBTN["Send/Stop button"] -->|working| STOP["AppState::stop → Backend::stop"]
  STOPBTN -->|idle| K
  AS -->|no current session| NEW["create_session"]
  AS --> ROUTE["route = Session"]
  NEW --> ST
  ROUTE --> ST["send_to"]
  ST -->|session still loading| TOAST["toast: still loading<br/>the message stays in the composer"]
  ST -->|a task runs| ADD["add_to_task → Backend::add_to_task<br/>a waiting message with an id"]
  ST -->|idle| START["start_task"]
  START --> S1["session.start(draft)<br/>the message shows at once"]
  S1 --> S2["the sidebar shows the new title"]
  S2 --> S3["starting[id]: messages sent before the task starts"]
  S3 --> S4["bridge.run → Backend::send(id, prompt) on tokio"]
  RETRY["Try again → AppState::retry"] --> R1["bridge.run → Backend::retry"]
  S4 --> FT["follow_task"]
  R1 --> FT
  FT -->|Err| UNDO["has_started(false) → undo_start<br/>→ AppEvent::NotSent: the draft goes back to the composer,<br/>a session made only for it is forgotten"]
  FT -->|Ok receiver| HS["has_started(true)<br/>held messages → add_to_task"]
  HS --> LOOP["while next_events(receiver):<br/>one recv, then try_recv all → one batch"]
  LOOP --> TE["AppState::take_events(id, batch)<br/>→ SessionState::apply, see 6"]
```

## 2. `Backend::start`: preparing the task (backend)

`backend/src/backend.rs`

```mermaid
flowchart TD
  SEND["Backend::send<br/>refused: empty prompt"] --> START
  RETRY["Backend::retry<br/>refused: empty transcript,<br/>or it ends with a final answer"] --> START
  START["start"] --> RT["running.start(id)<br/>refused if the session already works<br/>new CancellationToken"]
  RT --> OPEN["sessions.open(id)"]
  OPEN --> SET["settings_of(session) → settings.check()<br/>a wrong address is refused"]
  SET --> KEY["api_key(model)"]
  KEY --> AI["AiClient::new(settings, key)<br/>.with_attachments(folder)"]
  AI --> UM{"a new message?"}
  UM -->|send| MSG["user_message: at most MAX_PICTURES pictures,<br/>attach each picture, file, folder, paste, page, PDF"]
  UM -->|retry| NOMSG["no new message"]
  MSG --> PROJ
  NOMSG --> PROJ["projects.get(folder): the shared project index"]
  PROJ --> TOOLS["Tools::new(folder, settings, project, background)"]
  TOOLS --> CH["unbounded_channel: sender, receiver"]
  CH --> PAR{"a subchat?"}
  PAR -->|no| TEAM["Team::new(child stop token, sender)<br/>tools.with_team adds the agent tool"]
  PAR -->|yes| SPAWN
  TEAM --> SPAWN["tokio::spawn, and the receiver goes back to the window"]
  SPAWN --> ADDU["session.add_user_message(message)"]
  ADDU --> TL["last_task = None"]
  TL --> RUN["run_task(ai, tools, session, waiting, stop, on_event)<br/>inside catch_unwind, see 3"]
  RUN -->|panic| PERR["Err: internal error"]
  RUN --> RES{"result"}
  PERR --> RES
  RES -->|Err| AOC["answer_open_calls(FAILED)"]
  AOC --> FIN
  RES -->|Ok| FIN["finish: usage.seconds, TaskEnd,<br/>Done, Stopped or Failed, session.save<br/>Failed if the save fails"]
  FIN -->|Stopped or Failed| E1["UsageUpdated → drop the task:<br/>waiting messages go back → last event"]
  FIN -->|Done| CLOSE{"task.close():<br/>a message still waits?"}
  CLOSE -->|no| E2["the session is free → Done"]
  CLOSE -->|yes| TL
```

## 3. `run_task`: one turn after another (backend)

`backend/src/agent.rs`

```mermaid
flowchart TD
  P["prompt(): prompts/system_prompt.md with<br/>{team}: the subchat note · {folder} · {transcript}<br/>{catalog}: catalog::install, then the list of skills<br/>{project}: map.md, or a map made from the index,<br/>or 'the index is still being built, use grep'"] --> SP["tools.specs()"]
  SP --> T0["turn_started = now"]
  T0 --> A1["answer_open_calls(NOT_RUN)<br/>a call with no output gets a note"]
  A1 --> A2["session.save()<br/>a hand edit of transcript.json is taken in first"]
  A2 --> A3["take_in(held + waiting())<br/>add_user_message each → Event::MessagesRead"]
  A3 --> A4{"select: ai.send(prompt, messages, specs)<br/>or stop.cancelled, see 4"}
  A4 -->|stop| RN["Ok(None): Stopped"]
  A4 -->|Refused, and the transcript has a hand edit on trial| REST["transcript.restore: back to the last good one"] --> T0
  A4 -->|other error| RE["Err: Failed"]
  A4 -->|reply| B1["transcript.accept: the hand edit is kept"]
  B1 --> B2["usage.add_turn(tokens, reported cost)"]
  B2 --> B3["push Message::Assistant"]
  B3 --> B4["run_tools(calls, cut_off), see 5"]
  B4 --> B5["usage.seconds += time of the turn<br/>Event::UsageUpdated"]
  B5 --> C1{"no tool calls<br/>and not cut off?"}
  C1 -->|yes| C2{"held = waiting():<br/>a message waits?"}
  C2 -->|yes| T0
  C2 -->|no| DONE["Ok(Some(text)): Done"]
  C1 -->|no| C3{"cut off?"}
  C3 -->|yes| N1["note: cut off, continue"] --> N2
  C3 -->|no| N2["note: usage.status_line,<br/>the [codez] turn line"]
  N2 --> C4{"stopped?"}
  C4 -->|yes| RN
  C4 -->|no| T0
```

## 4. `AiClient::send`: asking the AI (backend)

`backend/src/llm/client.rs`

```mermaid
flowchart TD
  S["send"] --> R{"for wait_s in RETRY_WAITS"}
  R --> TS["try_send"]
  TS --> REQ["request(): system prompt, one chat_message per Message<br/>user_content: text, pictures, PDFs<br/>assistant_content: text, reasoning, tool calls<br/>tool specs, cache options"]
  REQ --> EX["exec_chat_stream<br/>header and read timeouts: SILENCE_LIMIT"]
  EX --> ST{"stream event"}
  ST -->|Chunk| EV1["Event::Text"]
  ST -->|ToolCallChunk| EV2["Event::WritingCommand: characters"]
  ST -->|End| REP["reply(): message, tool calls,<br/>tokens with cache reads and writes, cut_off"]
  EV1 --> ST
  EV2 --> ST
  TS -->|Temporary error| W["wait = max(wait_s, retry-after, capped)<br/>Event::Retrying, sleep"] --> R
  TS -->|reply or other error| OUT["return"]
  R -->|all waits used| LAST["one last try_send"]
```

## 5. `run_tools`: running the tool calls (backend)

`backend/src/agent.rs`, `backend/src/tools/`

```mermaid
flowchart TD
  F["files = session.output_files(n)"] --> G["first = 0"]
  G --> GR{"first < number of calls?"}
  GR -->|no| BACK["back to run_task"]
  GR -->|yes| RO["group: the read-only calls in a row from first,<br/>or the next call alone (Tools::is_read_only)"]
  RO --> BUF["run each, AT_ONCE = 4 at a time,<br/>results kept in order"]
  BUF --> C{"each call"}
  C -->|stopped| NR["NOT_RUN note, did not run"]
  C -->|last call of a cut-off reply| CUT["ToolStarted + ToolFinished: CUT_OFF"]
  C -->|otherwise| TSE["Event::ToolStarted"]
  TSE --> DIS{"Tools::run: which tool"}
  DIS -->|bash| BA["bash.rs: runs in the folder, ToolOutput live,<br/>output to a file, start and end to the model;<br/>background: true starts a background process"]
  DIS -->|search| SE["search.rs → project index:<br/>BM25, graph expansion, merge"]
  DIS -->|remember| RM["remember.rs → notes of a folder"]
  DIS -->|process| PR["background.rs: read or stop a process"]
  DIS -->|ask| ASK["ask.rs: checks the choices;<br/>the task ends and waits for the answer"]
  DIS -->|agent| AG["team.rs: start, wait, message, list, stop;<br/>each subchat runs Backend::start;<br/>Event::SubchatStarted and Subchat"]
  DIS -->|unknown| UN["error text"]
  BA --> ERR{"result"}
  SE --> ERR
  RM --> ERR
  PR --> ERR
  AG --> ERR
  UN --> ERR
  ERR -->|Err| ET["The tool could not run: ..."]
  ERR -->|Ok| OK["text"]
  ET --> TF["Event::ToolFinished"]
  OK --> TF
  NR --> PUSH
  CUT --> PUSH
  TF --> PUSH["usage.commands += 1 if it ran<br/>push Message::Output(call_id, text)"]
  PUSH --> NEXT["first = end of the group"] --> GR
```

## 6. Showing each event (window)

`frontend/src/features/session/state.rs`: `SessionState::apply`

```mermaid
flowchart LR
  B["batch of events<br/>AppState::take_events"] --> AP["SessionState::apply"]
  AP --> T["Text → the reply grows"]
  AP --> RY["Retrying → reason and wait"]
  AP --> WC["WritingCommand → characters written"]
  AP --> TS["ToolStarted → new command entry"]
  AP --> TO["ToolOutput → live output"]
  AP --> TF["ToolFinished → command done, its output"]
  AP --> UU["UsageUpdated → usage and context meter"]
  AP --> MR["MessagesRead → waiting messages join the chat"]
  AP --> D["Done → the task ends"]
  AP --> S["Stopped → ends, waiting message back to the composer"]
  AP --> FL["Failed → ends with the message and Try again"]
  AP --> SC["SubchatStarted, Subchat → the sidebar"]
```

## Stop

`Backend::stop` cancels the task's token, and with it the child tokens of its subchats, and stops the
session's background processes. `run_task` sees it in three places: while it waits for the AI, before each
tool call (the call gets the `NOT_RUN` note), and at the end of a turn. It then returns `Ok(None)`, and the
task ends as `Stopped`.

The words are in [domain.md](domain.md), the window in [frontend/architecture.md](frontend/architecture.md).
