# Models and providers

Codez works with Anthropic, OpenAI, Gemini, Groq, xAI, DeepSeek, OpenRouter, local models with Ollama, and any
endpoint that speaks one of their APIs.

## Choosing a model

Press <kbd>⌘</kbd> <kbd>M</kbd> (<kbd>Ctrl</kbd> <kbd>M</kbd>) to switch the model. The new model takes over from
the next task, with the whole transcript. The default for new sessions is in **Settings → Models and prices**.

## Model names

The name selects the provider too:

| Name | Provider |
|---|---|
| `gpt-6-sol` | OpenAI |
| `gemini-4-carbon` | Gemini |
| `groq::<model>` | Groq |
| `ollama::<model>` | Ollama, on your computer |

A name with `provider::` in front works for every provider.

## How much the model thinks

Pick the effort in the model list, or add an ending to the name: `-low`, `-medium`, `-high`, `-xhigh` or `-max`.
Higher effort is slower and costs more, and often gives better results on hard tasks. Ollama models have no effort.

## API keys

Add a key in **Settings → Providers and keys**. It is kept in the credential store of your system, under the name
of the provider. If none is saved, Codez uses a variable such as `OPENAI_API_KEY`. The terminal chat
(`cargo run -p codez-backend --example chat`) uses the same store and the same variables.

## Local models with Ollama

1. Install [Ollama](https://ollama.com) and pull a model, for example `ollama pull qwen3-coder:30b`.
2. In Codez, choose **Ollama**. The models that are running show up by themselves.

A local model costs nothing and your code never leaves your computer.

## Gateways and your own endpoint

Set **Custom address** in **Settings → Models and prices** to use a gateway or a local server, with the version in the
address, such as `http://localhost:8000/v1`.

## Prices

Codez shows the cost of every session from the list prices of the providers, in dollars per million tokens. The
price table is in **Settings → Models and prices**.
