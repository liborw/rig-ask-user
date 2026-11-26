use rig_harness::prelude::*;
use rig_tui::{
    PanelCanvas, Placement, TerminalSize, Theme, TuiPanel,
    ratatui::{
        layout::{Constraint, Layout, Rect},
        style::Stylize,
        text::{Line, Span},
        widgets::{Block, Borders, Padding, Paragraph, Widget},
    },
    wrap::wrap,
};

use serde::Deserialize;

use crate::{AskUserSettings, Questionnaire, form::Form};

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Presentation {
    #[default]
    Inline,
    Popup,
}

impl Presentation {
    pub fn panel(self, screen: Rect) -> Placement {
        if matches!(self, Self::Inline) && screen.width >= 24 && screen.height >= 16 {
            Placement::Bottom(Constraint::Length((screen.height / 2).min(12)))
        } else {
            Placement::Over {
                width: Constraint::Length((screen.width.saturating_mul(4) / 5).clamp(1, 76)),
                height: Constraint::Length((screen.height.saturating_mul(7) / 10).clamp(1, 16)),
            }
        }
    }
}

pub(super) fn place(
    settings: Res<AskUserSettings>,
    terminal: Option<Res<TerminalSize>>,
    mut panels: Query<&mut TuiPanel, With<Questionnaire>>,
) {
    let Some(terminal) = terminal else { return };
    for mut panel in &mut panels {
        panel.set_if_neq(TuiPanel::new(settings.placement.panel(terminal.0)));
    }
}

fn layout(form: &Form, area: Rect) -> [Rect; 3] {
    Layout::vertical([
        Constraint::Length(u16::from(form.has_summary())),
        Constraint::Fill(1),
        Constraint::Length(if area.width >= 64 { 1 } else { 2 }),
    ])
    .areas(area)
}

fn row_start(form: &Form, rows: usize, selected: usize, height: usize) -> usize {
    form.scroll
        .unwrap_or_else(|| {
            if selected >= height {
                selected + 1 - height
            } else {
                0
            }
        })
        .min(rows.saturating_sub(height))
}

fn frame(block: Block<'_>) -> Block<'_> {
    block.borders(Borders::ALL).padding(Padding::ZERO)
}

pub(super) fn scroll(form: &mut Form, area: Rect, delta: isize) {
    let inner = frame(Block::new()).inner(area);
    let [_, body, _] = layout(form, inner);
    let (rows, selected) = rows(form, usize::from(body.width));
    let height = usize::from(body.height);
    let start = row_start(form, rows.len(), selected, height);
    form.scroll = Some(
        start
            .saturating_add_signed(delta)
            .min(rows.len().saturating_sub(height)),
    );
}

pub(super) fn draw(
    mut panels: Query<(&Questionnaire, &TuiPanel, &mut PanelCanvas)>,
    theme: Option<Res<Theme>>,
) {
    let Some(theme) = theme else { return };
    for (panel, placement, mut canvas) in &mut panels {
        let form = &panel.form;
        let block = frame(if matches!(placement.placement, Placement::Bottom(_)) {
            theme.panel("AskUser")
        } else {
            theme.raised("AskUser")
        });
        let area = block.inner(canvas.area());
        canvas.render(block);
        if area.height < 3 || area.width == 0 {
            continue;
        }
        let [header, body, footer] = layout(form, area);
        if form.has_summary() {
            tabs(form, usize::from(header.width)).render(header, canvas.buffer_mut());
        }

        let (rows, selected) = rows(form, usize::from(body.width));
        let height = usize::from(body.height);
        let start = row_start(form, rows.len(), selected, height);
        Paragraph::new(
            rows.into_iter()
                .skip(start)
                .take(height)
                .collect::<Vec<_>>(),
        )
        .render(body, canvas.buffer_mut());
        let hint = match form.pages.get(form.tab) {
            Some(page) if !form.has_summary() && !page.checked.is_empty() => {
                "↑↓: move · Space: toggle · Enter: submit · Esc: cancel"
            }
            Some(_) if !form.has_summary() => "↑↓: choose · Enter: submit · Esc: cancel",
            Some(page) if !page.checked.is_empty() => {
                "Tab: pages · ↑↓: move · Space: toggle · Enter: next · Esc: cancel"
            }
            Some(_) => "Tab: browse · ↑↓: choose · Enter: confirm · Esc: cancel",
            None => "Tab: browse · Enter: submit · Esc: cancel",
        };
        Paragraph::new(hint)
            .dim()
            .wrap(rig_tui::ratatui::widgets::Wrap { trim: true })
            .render(footer, canvas.buffer_mut());
    }
}

fn tabs(form: &Form, width: usize) -> Line<'static> {
    let labels: Vec<_> = (0..form.pages.len())
        .map(|index| format!(" Q{} ", index + 1))
        .chain([" Summary ".to_owned()])
        .collect();
    let mut first = 0;
    let mut used: usize = labels[..=form.tab].iter().map(String::len).sum();
    while used > width && first < form.tab {
        used -= labels[first].len();
        first += 1;
    }
    let mut left = width;
    Line::from(
        labels
            .into_iter()
            .enumerate()
            .skip(first)
            .take_while(|(_, label)| {
                let fits = label.len() <= left;
                left = left.saturating_sub(label.len());
                fits
            })
            .map(|(index, label)| {
                if index == form.tab {
                    Span::raw(label).reversed().bold()
                } else {
                    Span::raw(label).dim()
                }
            })
            .collect::<Vec<_>>(),
    )
}

fn rows(form: &Form, width: usize) -> (Vec<Line<'static>>, usize) {
    let mut rows = Vec::new();
    let mut selected = 0;
    let mut add = |text: &str, style: fn(Line<'static>) -> Line<'static>| {
        let start = rows.len();
        for line in text.split('\n') {
            let safe: String = line
                .chars()
                .map(|ch| if ch.is_control() { ' ' } else { ch })
                .collect();
            rows.extend(
                wrap(&style(Line::raw(safe)), width)
                    .into_iter()
                    .map(|(row, _)| row),
            );
        }
        start
    };
    if let Some(message) = form.message {
        add(message, Line::bold);
    }
    if let Some(page) = form.pages.get(form.tab) {
        add(&page.question.title, Line::bold);
        if let Some(context) = &page.question.context {
            add(context, Line::dim);
        }
        for (index, choice) in page.question.options.iter().enumerate() {
            let active = page.selected == index;
            let marker = if active { "›" } else { " " };
            let checkbox = match page.checked.get(index) {
                Some(true) => "[x] ",
                Some(false) => "[ ] ",
                None => "",
            };
            let row = add(
                &format!("{marker} {checkbox}{}", choice.title),
                if active {
                    Line::reversed
                } else {
                    std::convert::identity
                },
            );
            if active {
                selected = row;
            }
            if let Some(description) = &choice.description {
                add(&format!("  {description}"), Line::dim);
            }
        }
        if page.question.allow_freeform {
            let text = if page.draft.is_empty() {
                "Type something"
            } else {
                &page.draft
            };
            if page.typing() {
                let cursor = if page.draft.is_empty() { "" } else { "▏" };
                add(&format!("› {text}{cursor}"), Line::reversed);
                // Follow the end of the draft when it wraps.
                selected = rows.len().saturating_sub(1);
            } else {
                add(&format!("  {text}"), std::convert::identity);
            }
        }
    } else {
        add("Review your answers", Line::bold);
        for (index, page) in form.pages.iter().enumerate() {
            add(
                &format!("{}. {}", index + 1, page.question.title),
                Line::bold,
            );
            if page.confirmed.is_empty() {
                add("  Not answered", Line::dim);
            } else {
                for answer in &page.confirmed {
                    add(&format!("  {}", answer.text()), std::convert::identity);
                }
            }
        }
    }
    (rows, selected)
}
