use super::*;
use rig_harness::{ask::AskPlugin, pick::PickPlugin};
use rig_tui::{Editor, TuiPlugin, TuiTestScreen};
use serde_json::{Value, json};

fn questions() -> Value {
    json!({"questions": [
        {"question": "What color?", "note": "Pick an accent.", "answers": [
            {"answer": "Blue", "note": "Recommended"}, {"answer": "Red"}
        ]},
        {"question": "What label?", "type_something": true}
    ]})
}

#[derive(Resource, Default)]
struct Prompts(Vec<(Entity, String, DeliveryMode, Option<String>)>);

#[derive(Resource, Default)]
struct SettledCalls(Vec<Entity>);

fn app(screen: bool) -> (App, Entity) {
    let mut app = App::new();
    app.set_error_handler(rig_harness::error::panic)
        .insert_resource(Invoked::default())
        .add_plugins((
            AgentPlugin,
            AskPlugin,
            PickPlugin,
            TuiPlugin,
            AskUserQuestionPlugin,
        ))
        .init_resource::<Prompts>()
        .init_resource::<SettledCalls>()
        .add_observer(
            |event: On<Deliver>,
             mut prompts: ResMut<Prompts>,
             editor: Query<&Editor, With<MainEditor>>| {
                prompts.0.push((
                    event.entity,
                    event.message.text().to_owned(),
                    event.message.mode,
                    editor.single().ok().map(|editor| editor.text().to_owned()),
                ));
            },
        )
        .add_observer(
            |event: On<Add<Settled>>,
             calls: Query<(), With<ToolRequest>>,
             mut settled: ResMut<SettledCalls>| {
                if calls.contains(event.entity) {
                    settled.0.push(event.entity);
                }
            },
        );
    app.finish();
    let agent = rig_harness::rig_ecs::spawn::spawn_root(app.world_mut(), ()).id();
    if screen {
        rig_tui::add_view(&mut app);
        app.insert_resource(ShownAgent(Some(agent)))
            .insert_resource(TerminalSize(rig_tui::ratatui::layout::Rect::new(
                0, 0, 70, 20,
            )))
            .insert_resource(TuiTestScreen::new(70, 20));
    }
    app.update();
    (app, agent)
}

fn open_call(app: &mut App, agent: Entity, args: Value) -> Entity {
    let name = message::ToolName::new("AskUserQuestion").unwrap();
    let call = ToolCall::from_wire("ask", message::ToolFunction::new(name, args));
    let entity = app
        .world_mut()
        .spawn((ToolRequest { call }, ForAgent(agent)))
        .id();
    app.update();
    entity
}

fn push(app: &mut App, event: Event) {
    app.world_mut()
        .resource_mut::<PendingInput>()
        .0
        .push(KeyInput::Event(event));
    app.update();
}

fn key(app: &mut App, code: KeyCode) {
    push(app, Event::Key(KeyEvent::new(code, KeyModifiers::NONE)));
}

fn screen(app: &App) -> String {
    app.world().resource::<TuiTestScreen>().rows().join("\n")
}

#[test]
fn summary_confirmation_sends_one_prompt_without_touching_the_draft() {
    let (mut app, agent) = app(true);
    key(&mut app, KeyCode::Char('d'));
    let call = open_call(&mut app, agent, questions());
    assert!(screen(&app).contains("Pick an accent."));
    assert!(screen(&app).contains("Recommended"));
    assert!(!screen(&app).contains("Type something"));
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Enter);
    assert!(screen(&app).contains("What label?"));
    key(&mut app, KeyCode::Enter); // Blank text stays on the same tab.
    assert!(screen(&app).contains("Type an answer before confirming."));
    push(&mut app, Event::Paste("Sky\nblue".into()));
    key(&mut app, KeyCode::Enter);
    assert!(screen(&app).contains("Review your answers"));
    assert!(screen(&app).contains("Sky blue"));
    assert!(app.world().resource::<Prompts>().0.is_empty());
    key(&mut app, KeyCode::Enter);
    assert_eq!(
        app.world().resource::<Prompts>().0,
        [(
            agent,
            "My answers:\n\n1. What color?\nAnswer: Red\n\n2. What label?\nAnswer: Sky blue".into(),
            DeliveryMode::Steer,
            Some("d".into()),
        )]
    );
    assert_eq!(app.world().resource::<KeyFocus>().0, None);
    assert!(app.world().resource::<SettledCalls>().0.contains(&call));
}

#[test]
fn incomplete_summary_goes_back_and_escape_sends_nothing() {
    let (mut app, agent) = app(true);
    open_call(&mut app, agent, questions());
    key(&mut app, KeyCode::Left);
    assert!(screen(&app).contains("Not answered"));
    key(&mut app, KeyCode::Enter);
    assert!(screen(&app).contains("Confirm each question before sending."));
    key(&mut app, KeyCode::Esc);
    assert!(app.world().resource::<Prompts>().0.is_empty());
    assert_eq!(app.world().resource::<KeyFocus>().0, None);
    assert!(!screen(&app).contains("AskUserQuestion"));
}

#[test]
fn headless_calls_settle_instead_of_waiting_for_input() {
    let (mut app, agent) = app(false);
    let call = open_call(&mut app, agent, questions());
    assert!(app.world().resource::<SettledCalls>().0.contains(&call));
    assert!(app.world().resource::<Prompts>().0.is_empty());
}

#[test]
fn a_custom_answer_can_replace_a_confirmed_choice() {
    let (mut app, agent) = app(true);
    open_call(
        &mut app,
        agent,
        json!({"questions": [{
            "question": "What color?", "answers": [{"answer": "Blue"}], "type_something": true
        }]}),
    );
    assert!(screen(&app).contains("Type something"));
    key(&mut app, KeyCode::Enter);
    assert!(screen(&app).contains("Blue"));
    key(&mut app, KeyCode::Left);
    key(&mut app, KeyCode::Down);
    push(&mut app, Event::Paste("Purple".into()));
    key(&mut app, KeyCode::Enter);
    assert!(screen(&app).contains("Purple"));
    assert!(app.world().resource::<Prompts>().0.is_empty());
    key(&mut app, KeyCode::Enter);
    let prompts = &app.world().resource::<Prompts>().0;
    assert_eq!(prompts.len(), 1);
    assert!(prompts[0].1.ends_with("Answer: Purple"));
}

#[test]
fn rejects_empty_forms_and_questions_without_an_answer_path() {
    for args in [
        json!({"questions": []}),
        json!({"questions": [{"question": "What?"}]}),
    ] {
        assert!(Form::new(serde_json::from_value(args).unwrap()).is_err());
    }
}
