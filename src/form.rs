use schemars::{JsonSchema, Schema};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(transform = exactly_one_question_field)]
pub(crate) struct Questions {
    /// Use for a single question, instead of `questions`.
    question: Option<Question>,
    /// Use for a batch, instead of `question`.
    #[schemars(length(min = 1))]
    questions: Option<Vec<Question>>,
}

// Keep a root object for tool providers, with oneOf expressing the two input forms.
fn exactly_one_question_field(schema: &mut Schema) {
    schema.insert(
        "oneOf".into(),
        json!([
            {"required": ["question"]},
            {"required": ["questions"]}
        ]),
    );
}

#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Question {
    pub title: String,
    pub context: Option<String>,
    #[serde(default)]
    pub options: Vec<Choice>,
    /// Include a "Type something" option. Defaults to false.
    #[serde(default)]
    pub allow_freeform: bool,
    /// Let the user select more than one option. Defaults to false.
    #[serde(default)]
    pub allow_multiple: bool,
}

#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Choice {
    pub title: String,
    pub description: Option<String>,
}

impl Questions {
    fn into_questions(self) -> Result<Vec<Question>, String> {
        let questions = match (self.question, self.questions) {
            (Some(question), None) => vec![question],
            (None, Some(questions)) if !questions.is_empty() => questions,
            _ => {
                return Err(
                    "Provide either question or a nonempty questions array, not both.".into(),
                );
            }
        };
        for (index, question) in questions.iter().enumerate() {
            let number = index + 1;
            if question.title.trim().is_empty() {
                return Err(format!("Question {number} has a blank title."));
            }
            if question.options.is_empty() && !question.allow_freeform {
                return Err(format!(
                    "Question {number} needs an option or allow_freeform: true."
                ));
            }
            if question
                .options
                .iter()
                .any(|choice| choice.title.trim().is_empty())
            {
                return Err(format!(
                    "Question {number} has an option with a blank title."
                ));
            }
        }
        Ok(questions)
    }
}

pub(crate) struct Form {
    pub pages: Vec<Page>,
    /// In a batch, `pages.len()` is the summary tab.
    pub tab: usize,
    /// Manual scroll override. Otherwise the view follows the selection.
    pub scroll: Option<usize>,
    pub message: Option<&'static str>,
}

pub(crate) struct Page {
    pub question: Question,
    pub selected: usize,
    pub checked: Vec<bool>,
    pub draft: String,
    pub confirmed: Vec<Answer>,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Answer {
    Choice { choice_index: usize, text: String },
    FreeText { text: String },
}

impl Answer {
    pub fn text(&self) -> &str {
        match self {
            Self::Choice { text, .. } | Self::FreeText { text } => text,
        }
    }
}

#[derive(Serialize)]
pub(crate) struct IndexedAnswer {
    question_index: usize,
    #[serde(flatten)]
    answer: Answer,
}

impl Form {
    pub fn new(args: Questions) -> Result<Self, String> {
        Ok(Self {
            pages: args
                .into_questions()?
                .into_iter()
                .map(|question| Page {
                    checked: if question.allow_multiple {
                        vec![false; question.options.len()]
                    } else {
                        Vec::new()
                    },
                    question,
                    selected: 0,
                    draft: String::new(),
                    confirmed: Vec::new(),
                })
                .collect(),
            tab: 0,
            scroll: None,
            message: None,
        })
    }

    fn go_to(&mut self, tab: usize) {
        self.tab = tab;
        self.scroll = None;
        self.message = None;
    }

    pub fn has_summary(&self) -> bool {
        self.pages.len() > 1
    }

    pub fn tab(&mut self, direction: isize) {
        if !self.has_summary() {
            return;
        }
        let last = self.pages.len();
        let next = if direction < 0 && self.tab == 0 {
            last
        } else if direction > 0 && self.tab == last {
            0
        } else {
            self.tab.saturating_add_signed(direction)
        };
        self.go_to(next);
    }

    pub fn select(&mut self, direction: isize) {
        if let Some(page) = self.pages.get_mut(self.tab) {
            let count = page.question.options.len() + usize::from(page.question.allow_freeform);
            page.selected = page
                .selected
                .saturating_add_signed(direction)
                .min(count - 1);
            self.scroll = None;
            self.message = None;
        }
    }

    pub fn toggle_choice(&mut self) -> bool {
        let Some(page) = self.pages.get_mut(self.tab) else {
            return false;
        };
        let Some(checked) = page.checked.get_mut(page.selected) else {
            return false;
        };
        *checked = !*checked;
        self.scroll = None;
        self.message = None;
        true
    }

    pub fn draft(&mut self) -> Option<&mut String> {
        let page = self.pages.get_mut(self.tab)?;
        if !page.typing() {
            return None;
        }
        self.message = None;
        self.scroll = None;
        Some(&mut page.draft)
    }

    pub fn confirm(&mut self) -> Option<Vec<IndexedAnswer>> {
        let has_summary = self.has_summary();
        if let Some(page) = self.pages.get_mut(self.tab) {
            let draft = page.draft.trim();
            let free_text = || Answer::FreeText {
                text: draft.to_owned(),
            };
            let choice = |choice_index: usize| Answer::Choice {
                choice_index,
                text: page.question.options[choice_index].title.clone(),
            };
            let answers = if page.question.allow_multiple {
                let mut answers: Vec<_> = page
                    .checked
                    .iter()
                    .enumerate()
                    .filter(|(_, checked)| **checked)
                    .map(|(index, _)| choice(index))
                    .collect();
                if !draft.is_empty() {
                    answers.push(free_text());
                }
                if answers.is_empty() {
                    self.message = Some(if page.typing() {
                        "Type an answer before confirming."
                    } else {
                        "Select an option with Space before confirming."
                    });
                    return None;
                }
                answers
            } else if page.typing() {
                if draft.is_empty() {
                    self.message = Some("Type an answer before confirming.");
                    return None;
                }
                vec![free_text()]
            } else {
                vec![choice(page.selected)]
            };
            page.confirmed = answers;
            if has_summary {
                self.go_to(self.tab + 1);
                return None;
            }
        }
        if let Some(first) = self.pages.iter().position(|page| page.confirmed.is_empty()) {
            self.go_to(first);
            self.message = Some("Confirm each question before submitting.");
            return None;
        }
        Some(
            self.pages
                .iter()
                .enumerate()
                .flat_map(|(question_index, page)| {
                    page.confirmed
                        .iter()
                        .cloned()
                        .map(move |answer| IndexedAnswer {
                            question_index,
                            answer,
                        })
                })
                .collect(),
        )
    }
}

impl Page {
    pub fn typing(&self) -> bool {
        self.question.allow_freeform && self.selected == self.question.options.len()
    }
}
