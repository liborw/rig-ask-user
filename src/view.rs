use rig_harness::prelude::*;
use rig_tui::{
    PanelCanvas, Theme,
    ratatui::{
        layout::{Constraint, Layout},
        style::Stylize,
        text::{Line, Span},
        widgets::{Paragraph, Widget},
    },
    wrap::wrap,
};

use crate::{Questionnaire, form::Form};

pub(super) fn draw(
    mut panels: Query<(&Questionnaire, &mut PanelCanvas)>,
    theme: Option<Res<Theme>>,
) {
    let Some(theme) = theme else { return };
    for (panel, mut canvas) in &mut panels {
        let form = &panel.form;
        let block = theme.raised(" AskUserQuestion ");
        let area = block.inner(canvas.area());
        canvas.render(block);
        if area.height < 3 || area.width == 0 {
            continue;
        }
        let [header, body, footer] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Fill(1),
            Constraint::Length(if area.width >= 52 { 1 } else { 2 }),
        ])
        .areas(area);
        tabs(form, usize::from(header.width)).render(header, canvas.buffer_mut());

        let (rows, selected) = rows(form, usize::from(body.width));
        let height = usize::from(body.height);
        let start = form
            .scroll
            .unwrap_or_else(|| {
                if selected >= height {
                    selected.saturating_sub(height / 2)
                } else {
                    0
                }
            })
            .min(rows.len().saturating_sub(height));
        Paragraph::new(
            rows.into_iter()
                .skip(start)
                .take(height)
                .collect::<Vec<_>>(),
        )
        .render(body, canvas.buffer_mut());
        let hint = if form.tab == form.pages.len() {
            "Tab: browse · Enter: send · Esc: cancel"
        } else {
            "Tab: browse · ↑↓: choose · Enter: confirm · Esc: cancel"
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
        add("", std::convert::identity);
    }
    if let Some(page) = form.pages.get(form.tab) {
        add(&page.question.question, Line::bold);
        if let Some(note) = &page.question.note {
            add(note, Line::dim);
        }
        add("", std::convert::identity);
        for (index, choice) in page.question.answers.iter().enumerate() {
            let active = page.selected == index;
            let marker = if active { "›" } else { " " };
            let row = add(
                &format!("{marker} {}", choice.answer),
                if active {
                    Line::reversed
                } else {
                    std::convert::identity
                },
            );
            if active {
                selected = row;
            }
            if let Some(note) = &choice.note {
                add(&format!("  {note}"), Line::dim);
            }
        }
        if page.question.type_something {
            if page.typing() {
                add("› Type something", Line::reversed);
                add(&format!("  {}▏", page.draft), std::convert::identity);
                // Follow the end of the draft when it wraps.
                selected = rows.len().saturating_sub(1);
            } else {
                add("  Type something", std::convert::identity);
            }
        }
    } else {
        add("Review your answers", Line::bold);
        add("", std::convert::identity);
        for (index, page) in form.pages.iter().enumerate() {
            add(
                &format!("{}. {}", index + 1, page.question.question),
                Line::bold,
            );
            add(
                &format!("  {}", page.confirmed.as_deref().unwrap_or("Not answered")),
                std::convert::identity,
            );
        }
    }
    (rows, selected)
}
