use schemars::JsonSchema;
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Questions {
    #[schemars(length(min = 1))]
    pub questions: Vec<Question>,
}

#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Question {
    pub question: String,
    pub note: Option<String>,
    #[serde(default)]
    pub answers: Vec<Choice>,
    /// Include a "Type something" option. Defaults to false.
    #[serde(default)]
    pub type_something: bool,
}

#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Choice {
    pub answer: String,
    pub note: Option<String>,
}

impl Questions {
    fn validate(&self) -> Result<(), String> {
        if self.questions.is_empty() {
            return Err("Provide at least one question.".into());
        }
        for (index, question) in self.questions.iter().enumerate() {
            let number = index + 1;
            if question.question.trim().is_empty() {
                return Err(format!("Question {number} is blank."));
            }
            if question.answers.is_empty() && !question.type_something {
                return Err(format!(
                    "Question {number} needs a choice or type_something: true."
                ));
            }
            if question
                .answers
                .iter()
                .any(|choice| choice.answer.trim().is_empty())
            {
                return Err(format!("Question {number} has a blank choice."));
            }
        }
        Ok(())
    }
}

pub(crate) struct Form {
    pub pages: Vec<Page>,
    /// `pages.len()` is the summary tab.
    pub tab: usize,
    /// Manual scroll override. Otherwise the view follows the selection.
    pub scroll: Option<usize>,
    pub message: Option<&'static str>,
}

pub(crate) struct Page {
    pub question: Question,
    pub selected: usize,
    pub draft: String,
    pub confirmed: Option<String>,
}

pub(crate) enum Confirmation {
    NotSent,
    Send(String),
}

impl Form {
    pub fn new(args: Questions) -> Result<Self, String> {
        args.validate()?;
        Ok(Self {
            pages: args
                .questions
                .into_iter()
                .map(|question| Page {
                    question,
                    selected: 0,
                    draft: String::new(),
                    confirmed: None,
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

    pub fn tab(&mut self, direction: isize) {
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
            let count = page.question.answers.len() + usize::from(page.question.type_something);
            page.selected = page
                .selected
                .saturating_add_signed(direction)
                .min(count - 1);
            self.scroll = None;
            self.message = None;
        }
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

    pub fn confirm(&mut self) -> Confirmation {
        if let Some(page) = self.pages.get_mut(self.tab) {
            let answer = if page.typing() {
                let text = page.draft.trim();
                if text.is_empty() {
                    self.message = Some("Type an answer before confirming.");
                    return Confirmation::NotSent;
                }
                text
            } else {
                &page.question.answers[page.selected].answer
            };
            page.confirmed = Some(answer.to_owned());
            self.go_to(self.tab + 1);
            return Confirmation::NotSent;
        }
        if let Some(first) = self.pages.iter().position(|page| page.confirmed.is_none()) {
            self.go_to(first);
            self.message = Some("Confirm each question before sending.");
            return Confirmation::NotSent;
        }
        let pairs = self
            .pages
            .iter()
            .enumerate()
            .map(|(index, page)| {
                let answer = page.confirmed.as_deref().expect("all questions confirmed");
                format!(
                    "{}. {}\nAnswer: {}",
                    index + 1,
                    page.question.question,
                    answer
                )
            })
            .collect::<Vec<_>>();
        Confirmation::Send(format!("My answers:\n\n{}", pairs.join("\n\n")))
    }
}

impl Page {
    pub fn typing(&self) -> bool {
        self.question.type_something && self.selected == self.question.answers.len()
    }
}
