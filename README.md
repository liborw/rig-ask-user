# AskUserQuestion for Rig

Let a Rig agent ask several questions in one terminal form. The user can choose preset answers, type their own where allowed, and review everything before sending.

## Install

From this repository, with Rig 0.47.1:

```sh
rig plugin add ask_user_question::AskUserQuestionPlugin --path .
rig
```

If Rig is already running, use `/reload`. The tool requires an interactive Rig terminal and a call from the agent shown there. Send all questions in one call; the plugin opens one questionnaire at a time.

## Tool input

The tool is named `AskUserQuestion`. Example arguments:

```json
{
  "questions": [
    {
      "question": "What color should we use?",
      "note": "This is the accent color.",
      "answers": [
        { "answer": "Blue", "note": "Recommended for this theme." },
        { "answer": "Red" }
      ],
      "type_something": true
    },
    {
      "question": "Use the same color in dark mode?",
      "answers": [{ "answer": "Yes" }, { "answer": "No" }]
    }
  ]
}
```

Supply at least one question. Question and answer notes are optional. Each question needs at least one choice unless `type_something` is `true`. The flag defaults to `false`; when `true`, it adds a **Type something** row. Omit `answers` (or pass `[]`) for a free-text-only question.

## Keyboard controls

| Key | Action |
| --- | --- |
| **↑ / ↓** | Select an answer on a question tab; scroll on the summary. |
| **Enter** | Confirm the selected answer and advance. On the summary, send once every question is confirmed. |
| **Tab / Shift+Tab** or **← / →** | Switch tabs, including the summary. To revise an answer, revisit the question and confirm it again. |
| **Page Up / Page Down** | Scroll long questions, notes, or the summary. |
| **Esc** | Cancel without sending an answer. |

When **Type something** is selected, type or paste a single-line answer. Blank text cannot be confirmed. The final confirmation sends one new user message to the calling agent as its next prompt, with the answers in question order. The tool result only acknowledges submission; the answers are in the user message. The form does not modify your unsent draft.

## Development

Run `cargo fmt --all -- --check`, `cargo clippy --all-targets`, and `cargo test` from this repository.
