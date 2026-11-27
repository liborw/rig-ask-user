# rig-ask-user

Let a Rig agent ask one question or a batch in the terminal. Choose preset answers, type your own where allowed, and review batches before submitting.

## Install

From this repository, with Rig 0.47.1:

```sh
rig plugin add ask_user::AskUserPlugin --path .
rig
```

If upgrading, first remove any old registration under `ask_user_question::AskUser` or `ask_user_question::AskUserQuestionPlugin` with `rig plugin remove <type>`.

If Rig is already running, use `/reload`. The tool requires an interactive Rig terminal and a call from the agent shown there. Send all questions in one call; the plugin opens one questionnaire at a time.

## Display settings

Questions appear inline between the transcript and the prompt by default. To use a compact centered popup instead, add this to `$RIG_HOME/settings.toml` (`~/.rig/settings.toml` by default) and run `/reload`:

```toml
[ask_user]
placement = "popup" # "inline" is the default
```

Inline mode falls back to a popup on small terminals.

## Tool input

The `ask_user` tool accepts either `question` for one question or `questions` for a nonempty batch. Use exactly one.

Single question:

```json
{
  "question": {
    "title": "What color should we use?",
    "context": "This is the accent color.",
    "options": [
      { "title": "Blue", "description": "Recommended for this theme." },
      { "title": "Red" }
    ],
    "allow_freeform": true,
    "allow_multiple": false
  }
}
```

Batch:

```json
{
  "questions": [
    {
      "title": "Which colors should we use?",
      "options": [{ "title": "Blue" }, { "title": "Red" }],
      "allow_freeform": true,
      "allow_multiple": true
    },
    {
      "title": "Use the same colors in dark mode?",
      "options": [{ "title": "Yes" }, { "title": "No" }]
    }
  ]
}
```

`context` and option `description` are optional. Both `allow_freeform` and `allow_multiple` default to `false`. Each question needs at least one option unless `allow_freeform` is `true`. Omit `options` (or pass `[]`) for a free-text-only question. With both flags enabled, the user can combine checked options with one typed answer.

## Tool result

Submitting returns JSON on the original tool call, not as a new user message:

```json
{
  "status": "submitted",
  "answers": [
    { "question_index": 0, "kind": "choice", "choice_index": 0, "text": "Blue" },
    { "question_index": 0, "kind": "free_text", "text": "Purple" },
    { "question_index": 1, "kind": "choice", "choice_index": 0, "text": "Yes" }
  ]
}
```

Answers are in question order. Both indices are zero-based; `choice_index` refers to the input `options` array and is present only for preset choices. Multiple answers to a question share its `question_index`, with choices in option order followed by free text. The summary shows the question titles; the result omits them. Cancelling returns `{"status":"cancelled"}` without partial answers.

## Keyboard controls

| Key | Action |
| --- | --- |
| **↑ / ↓** | Move between options on a question tab; scroll on the summary. |
| **Space** | Check or uncheck the highlighted option on a multi-select question. |
| **Enter** | Submit a single question immediately. In a batch, confirm the highlighted answer (or checked options and any typed answer), advance, then submit from the summary. |
| **Tab / Shift+Tab** or **← / →** | Switch tabs in a batch. To revise an answer, revisit the question and confirm it again. |
| **Page Up / Page Down** | Scroll long questions, notes, or the summary. |
| **Esc** | Cancel without sending an answer. |

When **Type something** is selected, type or paste a single-line answer. Your text replaces the placeholder in the same row. Blank text cannot be confirmed. The form does not modify your unsent draft.

## Development

Run `cargo fmt --all -- --check`, `cargo clippy --all-targets`, and `cargo test` from this repository.
