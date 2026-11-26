//! A Rig tool that collects answers in a terminal form and returns them as JSON.

mod form;
mod view;

use form::{Form, IndexedAnswer, Questions};
use rig_harness::{prelude::*, rig_core::tool::ToolOutput};
use rig_tui::{
    InputContext, InputSystems, KeyFocus, KeyInput, MainEditor, PanelCanvas, PendingInput,
    RequestRedraw, TerminalSize, TuiKeys, TuiPanel, TuiSystems,
    crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    ratatui::layout::Rect,
};
use serde::Deserialize;
use serde_json::json;

#[derive(Default)]
pub struct AskUser;

// Keep existing Rig registrations working under the old plugin path.
pub use AskUser as AskUserQuestionPlugin;

#[derive(Default, Resource, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct AskUserSettings {
    placement: view::Presentation,
}

#[derive(Component)]
struct Questionnaire {
    call: Entity,
    agent: Entity,
    form: Form,
}

impl Plugin for AskUser {
    fn build(&self, app: &mut App) {
        app.add_setting::<AskUserSettings>("ask_user").add_open_tool(
            "ask_user",
            "Ask the user in the terminal. Provide either question for one question or questions \
             for a batch. Set allow_freeform to offer a text answer, and allow_multiple to allow \
             checking several options. Returns JSON with status submitted and answers in question \
             order, or status cancelled. Each answer has a zero-based question_index, kind \
             (choice or free_text), text, and for choices a zero-based choice_index. \
             Multiple answers to one question share its question_index.",
            ToolOptions::default(),
            open,
        )
        .add_systems(TuiKeys, handle_input.in_set(InputSystems::Filter))
        .add_systems(
            PostUpdate,
            (
                (close_stale, view::place).chain().in_set(TuiSystems::Prepare),
                view::draw.in_set(TuiSystems::Draw),
            ),
        );
    }
}

type OpenCalls<'w, 's> = Query<'w, 's, &'static mut Decision, Without<Outcome>>;

fn open(
    event: On<ToolCalled<Questions>>,
    shown: Option<Res<ShownAgent>>,
    editor: Query<(), With<MainEditor>>,
    (focus, terminal, settings): (
        Option<ResMut<KeyFocus>>,
        Option<Res<TerminalSize>>,
        Res<AskUserSettings>,
    ),
    mut calls: OpenCalls,
    mut commands: Commands,
) {
    let screen = terminal.map_or(Rect::default(), |size| size.0);
    let Some(mut focus) = focus.filter(|_| !editor.is_empty() && !screen.is_empty()) else {
        decide(
            &mut calls,
            event.call,
            ToolResult::skipped("ask_user requires the terminal UI."),
        );
        return;
    };
    if shown.and_then(|shown| shown.0) != Some(event.agent) {
        decide(
            &mut calls,
            event.call,
            ToolResult::skipped("The calling agent is not shown in the terminal UI."),
        );
        return;
    }
    if focus.0.is_some() {
        decide(
            &mut calls,
            event.call,
            ToolResult::skipped(
                "Another panel is already active. Ask all questions in a single call.",
            ),
        );
        return;
    }
    let form = match Form::new(event.args.clone()) {
        Ok(form) => form,
        Err(reason) => {
            decide(&mut calls, event.call, ToolResult::skipped(reason));
            return;
        }
    };
    let panel = commands.spawn((
        Questionnaire {
            call: event.call,
            agent: event.agent,
            form,
        },
        TuiPanel::new(settings.placement.panel(screen)),
    ));
    focus.0 = Some(panel.id());
}

fn decide(calls: &mut OpenCalls, call: Entity, result: ToolResult) -> bool {
    calls
        .get_mut(call)
        .is_ok_and(|mut decision| decision.decide(Decider::plugin("ask_user_question"), result))
}

fn close_stale(
    panels: Query<(Entity, &Questionnaire)>,
    shown: Option<Res<ShownAgent>>,
    focus: Option<Res<KeyFocus>>,
    wake: Option<Res<Wake>>,
    mut calls: OpenCalls,
    mut commands: Commands,
) {
    for (entity, panel) in &panels {
        let live = calls
            .get(panel.call)
            .is_ok_and(|decision| !decision.is_decided());
        let visible = shown.as_ref().and_then(|shown| shown.0) == Some(panel.agent)
            && focus.as_ref().and_then(|focus| focus.0) == Some(entity);
        if live && visible {
            continue;
        }
        if live
            && decide(
                &mut calls,
                panel.call,
                ToolResult::skipped("Questionnaire closed before submission."),
            )
            && let Some(wake) = &wake
        {
            wake.wake();
        }
        commands.entity(entity).despawn();
    }
}

fn handle_input(
    mut panels: Query<(&mut Questionnaire, &PanelCanvas)>,
    (focus, input): (Res<KeyFocus>, Res<InputContext>),
    mut pending: ResMut<PendingInput>,
    mut calls: OpenCalls,
    wake: Res<Wake>,
    mut redraw: MessageWriter<RequestRedraw>,
    mut commands: Commands,
) {
    let Some(entity) = focus.0 else { return };
    let Ok((mut panel, canvas)) = panels.get_mut(entity) else {
        return;
    };
    if !calls
        .get(panel.call)
        .is_ok_and(|decision| !decision.is_decided())
    {
        return;
    }
    // Rig's own picker is drawn above overlays and gets its keys first.
    if input.picking().is_some() || input.answering().is_some() {
        return;
    }
    let mut finished = false;
    pending.0.retain(|item| {
        if finished {
            return true;
        }
        match item {
            KeyInput::Event(Event::Key(key)) => {
                let output = match key_action(&mut panel.form, *key, canvas.area()) {
                    Action::Stay => None,
                    Action::Cancel => Some(json!({"status": "cancelled"})),
                    Action::Submit(answers) => {
                        Some(json!({"status": "submitted", "answers": answers}))
                    }
                };
                if let Some(output) = output {
                    decide(
                        &mut calls,
                        panel.call,
                        ToolResult::success(ToolOutput::json(output)),
                    );
                    commands.entity(entity).despawn();
                    wake.wake();
                    finished = true;
                }
            }
            KeyInput::Event(Event::Paste(text)) => {
                if let Some(draft) = panel.form.draft() {
                    draft.extend(
                        text.chars()
                            .map(|ch| {
                                if ch.is_whitespace() && ch.is_control() {
                                    ' '
                                } else {
                                    ch
                                }
                            })
                            .filter(|ch| !ch.is_control()),
                    );
                }
            }
            KeyInput::Event(Event::Resize(..) | Event::FocusGained | Event::FocusLost) => {
                return true;
            }
            _ => return false,
        }
        redraw.write(RequestRedraw);
        false
    });
}

enum Action {
    Stay,
    Cancel,
    Submit(Vec<IndexedAnswer>),
}

fn key_action(form: &mut Form, key: KeyEvent, area: Rect) -> Action {
    use KeyCode::*;
    let modifiers = key.modifiers;
    if key.kind == KeyEventKind::Release {
        return Action::Stay;
    }
    match (key.code, modifiers) {
        (Esc, KeyModifiers::NONE) | (Char('c'), KeyModifiers::CONTROL) => return Action::Cancel,
        (Tab | Right, KeyModifiers::NONE) => form.tab(1),
        (BackTab, _) | (Tab, KeyModifiers::SHIFT) | (Left, KeyModifiers::NONE) => form.tab(-1),
        (Up, KeyModifiers::NONE) if form.tab < form.pages.len() => form.select(-1),
        (Down, KeyModifiers::NONE) if form.tab < form.pages.len() => form.select(1),
        (PageUp | PageDown | Up | Down, KeyModifiers::NONE) => {
            let delta = match key.code {
                PageUp => -5,
                PageDown => 5,
                Up => -1,
                _ => 1,
            };
            view::scroll(form, area, delta);
        }
        (Char(' '), KeyModifiers::NONE)
            if key.kind == KeyEventKind::Press && form.toggle_choice() => {}
        (Enter, KeyModifiers::NONE) if key.kind == KeyEventKind::Press => {
            if let Some(answers) = form.confirm() {
                return Action::Submit(answers);
            }
        }
        (Backspace, KeyModifiers::NONE) => {
            if let Some(draft) = form.draft() {
                draft.pop();
            }
        }
        (Char(ch), KeyModifiers::NONE | KeyModifiers::SHIFT) if !ch.is_control() => {
            if let Some(draft) = form.draft() {
                draft.push(ch);
            }
        }
        _ => {}
    }
    Action::Stay
}

#[cfg(test)]
mod tests;
