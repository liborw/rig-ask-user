use super::*;
use rig_harness::{ask::AskPlugin, pick::PickPlugin};
use rig_tui::{Editor, TuiPlugin, TuiTestScreen};
use serde_json::{Value, json};

fn questions() -> Value {
    json!({"questions": [
        {"title": "What color?", "context": "Pick an accent.", "options": [
            {"title": "Blue", "description": "Recommended"}, {"title": "Red"}
        ]},
        {"title": "What label?", "allow_freeform": true}
    ]})
}

#[derive(Resource, Default)]
struct Prompts(usize);

#[derive(Resource, Default)]
struct SettledCalls(Vec<(Entity, ToolResult)>);

fn result(app: &App, call: Entity) -> &ToolResult {
    let calls = &app.world().resource::<SettledCalls>().0;
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, call);
    &calls[0].1
}

fn result_json(app: &App, call: Entity) -> Value {
    let result = result(app, call);
    assert!(result.is_success());
    let content = result.output().clone().into_content();
    let [message::ToolResultContent::Json { value }] = content.as_slice() else {
        panic!("expected a single JSON result, got {content:?}");
    };
    value.clone()
}

fn app(screen: bool) -> (App, Entity) {
    app_with_settings(screen, "")
}

fn app_with_settings(screen: bool, settings: &str) -> (App, Entity) {
    let mut app = App::new();
    app.set_error_handler(rig_harness::error::panic)
        .insert_resource(Invoked::default())
        .insert_resource(Settings::from_toml(settings))
        .add_plugins((
            AgentPlugin,
            AskPlugin,
            PickPlugin,
            TuiPlugin,
            AskUserQuestionPlugin,
        ))
        .init_resource::<Prompts>()
        .init_resource::<SettledCalls>()
        .add_observer(|_: On<Deliver>, mut prompts: ResMut<Prompts>| {
            prompts.0 += 1;
        })
        .add_observer(
            |event: On<Add<Settled>>,
             calls: Query<&Outcome, With<ToolRequest>>,
             mut settled: ResMut<SettledCalls>| {
                if let Ok(outcome) = calls.get(event.entity) {
                    settled.0.push((event.entity, outcome.tool_result()));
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
    let name = message::ToolName::new("AskUser").unwrap();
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
fn summary_confirmation_returns_json_without_sending_a_prompt_or_touching_the_draft() {
    let (mut app, agent) = app(true);
    key(&mut app, KeyCode::Char('d'));
    let call = open_call(&mut app, agent, questions());
    assert!(screen(&app).contains(" AskUser "));
    assert!(matches!(
        panel_placement(&mut app),
        rig_tui::Placement::Bottom(_)
    ));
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
    assert!(screen(&app).contains("What color?"));
    assert!(screen(&app).contains("What label?"));
    assert!(app.world().resource::<SettledCalls>().0.is_empty());
    key(&mut app, KeyCode::Enter);
    assert_eq!(
        result_json(&app, call),
        json!({"status": "submitted", "answers": [
            {"question_index": 0, "kind": "choice", "choice_index": 1, "text": "Red"},
            {"question_index": 1, "kind": "free_text", "text": "Sky blue"}
        ]})
    );
    assert_eq!(app.world().resource::<Prompts>().0, 0);
    let world = app.world_mut();
    assert_eq!(world.resource::<KeyFocus>().0, None);
    assert_eq!(
        world
            .query_filtered::<&Editor, With<MainEditor>>()
            .single(world)
            .unwrap()
            .text(),
        "d"
    );
}

#[test]
fn incomplete_summary_goes_back_and_escape_returns_no_partial_answers() {
    let (mut app, agent) = app(true);
    let call = open_call(&mut app, agent, questions());
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Right);
    assert!(screen(&app).contains("Not answered"));
    key(&mut app, KeyCode::Enter);
    assert!(screen(&app).contains("Confirm each question before submitting."));
    assert!(app.world().resource::<SettledCalls>().0.is_empty());
    key(&mut app, KeyCode::Esc);
    assert_eq!(result_json(&app, call), json!({"status": "cancelled"}));
    assert_eq!(app.world().resource::<Prompts>().0, 0);
    assert_eq!(app.world().resource::<KeyFocus>().0, None);
    assert!(!screen(&app).contains(" AskUser "));
}

#[test]
fn headless_calls_settle_instead_of_waiting_for_input() {
    let (mut app, agent) = app(false);
    let call = open_call(&mut app, agent, questions());
    assert!(result(&app, call).is_skipped());
    assert_eq!(app.world().resource::<Prompts>().0, 0);
}

#[test]
fn one_question_submits_directly_and_free_text_replaces_the_placeholder() {
    let (mut app, agent) = app(true);
    let call = open_call(
        &mut app,
        agent,
        json!({"question": {
            "title": "What color?", "options": [{"title": "Blue"}], "allow_freeform": true
        }}),
    );
    let before = screen(&app);
    assert!(before.contains("│What color?"));
    assert!(!before.contains("Summary"));
    assert!(!before.contains(" Q1 "));
    let input_row = before
        .lines()
        .position(|row| row.contains("Type something"))
        .unwrap();
    key(&mut app, KeyCode::Left);
    key(&mut app, KeyCode::Tab);
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Enter);
    assert!(app.world().resource::<SettledCalls>().0.is_empty());
    push(&mut app, Event::Paste("Purple".into()));
    let typing = screen(&app);
    assert!(!typing.contains("Type something"));
    assert!(typing.lines().nth(input_row).unwrap().contains("› Purple▏"));
    key(&mut app, KeyCode::Enter);
    assert_eq!(
        result_json(&app, call),
        json!({"status": "submitted", "answers": [
            {"question_index": 0, "kind": "free_text", "text": "Purple"}
        ]})
    );
    assert_eq!(app.world().resource::<Prompts>().0, 0);
}

fn panel_placement(app: &mut App) -> rig_tui::Placement {
    let world = app.world_mut();
    world
        .query_filtered::<&TuiPanel, With<Questionnaire>>()
        .single(world)
        .unwrap()
        .placement
}

#[test]
fn popup_can_be_configured_and_multiple_options_can_be_combined_with_freeform() {
    let (mut app, agent) = app_with_settings(true, "[ask_user]\nplacement = 'popup'");
    let call = open_call(
        &mut app,
        agent,
        json!({"question": {
            "title": "Which colors?", "options": [{"title": "Blue"}, {"title": "Red"}, {"title": "Green"}],
            "allow_multiple": true, "allow_freeform": true
        }}),
    );
    assert!(matches!(
        panel_placement(&mut app),
        rig_tui::Placement::Over { .. }
    ));
    key(&mut app, KeyCode::Enter);
    assert!(screen(&app).contains("Select an option with Space"));
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Char(' '));
    assert!(screen(&app).contains("[x] Green"));
    key(&mut app, KeyCode::Up);
    key(&mut app, KeyCode::Char(' '));
    key(&mut app, KeyCode::Char(' ')); // Toggle Red back off.
    key(&mut app, KeyCode::Up);
    key(&mut app, KeyCode::Char(' '));
    for _ in 0..3 {
        key(&mut app, KeyCode::Down);
    }
    push(&mut app, Event::Paste("Pale".into()));
    key(&mut app, KeyCode::Char(' '));
    push(&mut app, Event::Paste("purple".into()));
    assert!(screen(&app).contains("› Pale purple▏"));
    key(&mut app, KeyCode::Enter);
    assert_eq!(
        result_json(&app, call),
        json!({"status": "submitted", "answers": [
            {"question_index": 0, "kind": "choice", "choice_index": 0, "text": "Blue"},
            {"question_index": 0, "kind": "choice", "choice_index": 2, "text": "Green"},
            {"question_index": 0, "kind": "free_text", "text": "Pale purple"}
        ]})
    );
}

#[test]
fn a_one_element_batch_also_submits_without_summary() {
    let (mut app, agent) = app(true);
    let call = open_call(
        &mut app,
        agent,
        json!({"questions": [{
            "title": "What color?", "options": [{"title": "Blue"}]
        }]}),
    );
    assert!(!screen(&app).contains("Summary"));
    key(&mut app, KeyCode::Enter);
    assert_eq!(
        result_json(&app, call),
        json!({"status": "submitted", "answers": [
            {"question_index": 0, "kind": "choice", "choice_index": 0, "text": "Blue"}
        ]})
    );
}

#[test]
fn input_schema_accepts_exactly_one_question_field() {
    use rig_harness::rig_core::tool::validate::validate;
    let schema = args_schema::<Questions>();
    let single = json!({"question": {"title": "What?", "allow_freeform": true}});
    assert_eq!(schema["type"], "object");
    for args in [single.clone(), questions()] {
        assert!(validate(&schema, &args).is_ok());
        assert!(Form::new(serde_json::from_value(args).unwrap()).is_ok());
    }
    for args in [
        json!({}),
        json!({"questions": []}),
        json!({"question": single["question"], "questions": questions()["questions"]}),
    ] {
        assert!(validate(&schema, &args).is_err());
        assert!(Form::new(serde_json::from_value(args).unwrap()).is_err());
    }
    assert!(
        Form::new(serde_json::from_value(json!({"question": {"title": "What?"}})).unwrap())
            .is_err()
    );
}
