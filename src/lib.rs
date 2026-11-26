//! A Rig tool that collects answers in a terminal form and submits them as a user prompt.

mod form;
mod view;

use form::{Confirmation, Form, Questions};
use rig_harness::prelude::*;
use rig_tui::{
    InputContext, InputSystems, KeyFocus, KeyInput, MainEditor, PendingInput, Placement,
    RequestRedraw, Sent, TerminalSize, TuiKeys, TuiPanel, TuiSystems,
    crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    ratatui::layout::Constraint,
};

#[derive(Default)]
pub struct AskUserQuestionPlugin;

#[derive(Component)]
struct Questionnaire {
    call: Entity,
    agent: Entity,
    form: Form,
}

impl Plugin for AskUserQuestionPlugin {
    fn build(&self, app: &mut App) {
        app.add_open_tool(
            "AskUserQuestion",
            "Ask the user one or more questions in the terminal. Give choices, and set \
             type_something to true when a free-text answer is useful. Wait for the user's \
             next message for the answers; the tool result only acknowledges submission.",
            ToolOptions::default(),
            open,
        )
        .add_systems(TuiKeys, handle_input.in_set(InputSystems::Filter))
        .add_systems(
            PostUpdate,
            (
                close_stale.in_set(TuiSystems::Prepare),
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
    (focus, terminal): (Option<ResMut<KeyFocus>>, Option<Res<TerminalSize>>),
    mut calls: OpenCalls,
    mut commands: Commands,
) {
    let Some(mut focus) =
        focus.filter(|_| !editor.is_empty() && terminal.is_some_and(|size| !size.0.is_empty()))
    else {
        decide(
            &mut calls,
            event.call,
            ToolResult::skipped("AskUserQuestion requires the terminal UI."),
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
        TuiPanel::new(Placement::Over {
            width: Constraint::Percentage(94),
            height: Constraint::Percentage(90),
        }),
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
    mut panels: Query<(Entity, &mut Questionnaire)>,
    (focus, input): (Res<KeyFocus>, Res<InputContext>),
    mut pending: ResMut<PendingInput>,
    mut calls: OpenCalls,
    wake: Res<Wake>,
    mut redraw: MessageWriter<RequestRedraw>,
    mut commands: Commands,
) {
    let Some(entity) = focus.0 else { return };
    let Ok((_, mut panel)) = panels.get_mut(entity) else {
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
            KeyInput::Event(Event::Key(key)) => match key_action(&mut panel.form, *key) {
                Action::Stay => {}
                Action::Cancel => {
                    decide(
                        &mut calls,
                        panel.call,
                        ToolResult::skipped("The user cancelled the questionnaire."),
                    );
                    commands.entity(entity).despawn();
                    wake.wake();
                    finished = true;
                }
                Action::Send(prompt) => {
                    if decide(
                        &mut calls,
                        panel.call,
                        ToolResult::success("Answers submitted as a user message.".into()),
                    ) {
                        commands.write_message(Sent(prompt.clone()));
                        commands.trigger(
                            Deliver::new(panel.agent, prompt, DeliveryMode::Steer).literal(),
                        );
                    }
                    commands.entity(entity).despawn();
                    wake.wake();
                    finished = true;
                }
            },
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
    Send(String),
}

fn key_action(form: &mut Form, key: KeyEvent) -> Action {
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
            form.scroll = Some(form.scroll.unwrap_or(0).saturating_add_signed(delta));
        }
        (Enter, KeyModifiers::NONE) if key.kind == KeyEventKind::Press => {
            if let Confirmation::Send(prompt) = form.confirm() {
                return Action::Send(prompt);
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
