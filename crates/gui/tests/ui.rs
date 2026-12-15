//! Interface tests (plan 3.10): the screens are drawn in a headless `egui_kittest` harness and driven the way
//! a user would, through the accessibility tree: find a button by its label, click it, type into a field.
//!
//! No daemon and no window. What a click *asks for* is read from the [`Outcome`] the screen returns (a
//! backend `Command` or a navigation), which is the screen's whole contract (`views/mod.rs`); what the daemon
//! answers is fed back through `AppState::apply`, as the shell does.
//!
//! Labels come from the `i18n` tables, not from literal pt-BR strings, so a reworded text does not break
//! them. The file-picker buttons ("Escolher...") are never clicked: `rfd` would open a real dialog.

use std::time::Instant;

use eframe::egui::{self, Key, Modifiers, accesskit::Role};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use win_scheduler_optimized_core::logs::{LogChunk, LogEntry, LogKind};
use win_scheduler_optimized_core::{Execution, ExecutionId, ExecutionStatus, Task, TaskOverview, Trigger};
use win_scheduler_optimized_gui::backend::{Command, ConnectionState, LogUpdate, Update};
use win_scheduler_optimized_gui::i18n::{self, Text as Common, editor as editor_text, log_view as log_text};
use win_scheduler_optimized_gui::state::{AppState, Screen};
use win_scheduler_optimized_gui::views::dashboard::DashboardView;
use win_scheduler_optimized_gui::views::editor::TaskEditorView;
use win_scheduler_optimized_gui::views::log_view::LogScreen;
use win_scheduler_optimized_gui::views::{Outcome, theme};

/// A screen, the state it draws, and everything it has asked for so far.
struct Fixture<V> {
    view: V,
    state: AppState,
    commands: Vec<Command>,
    navigations: Vec<Screen>,
}

impl<V> Fixture<V> {
    fn take(&mut self, outcome: Outcome) {
        self.commands.extend(outcome.commands);
        self.navigations.extend(outcome.navigate);
    }
}

/// A harness that draws `show` every frame over `state`, in a window wide enough for the screens' tables.
///
/// `check_names` turns on kittest's check that every widget has an accessible name. The task editor fails
/// it today (see `editor()`), so it passes `false`; the other screens are checked.
fn harness<V: 'static>(
    view: V,
    state: AppState,
    check_names: bool,
    show: fn(&mut V, &mut egui::Ui, &mut AppState) -> Outcome,
) -> Harness<'static, Fixture<V>> {
    Harness::builder()
        .with_size(egui::vec2(1100.0, 760.0))
        .with_accessibility_check(check_names)
        .with_context_setup(theme::apply_style)
        .build_ui_state(
            move |ui, fixture: &mut Fixture<V>| {
                let outcome = show(&mut fixture.view, ui, &mut fixture.state);
                fixture.take(outcome);
            },
            Fixture {
                view,
                state,
                commands: Vec::new(),
                navigations: Vec::new(),
            },
        )
}

fn connected() -> AppState {
    let mut state = AppState::default();
    state.connection = ConnectionState::Connected {
        version: "0.1.0".into(),
        protocol: win_scheduler_optimized_ipc::PROTOCOL_VERSION,
    };
    state
}

fn overview(task: &Task, running: bool) -> TaskOverview {
    TaskOverview {
        task: task.clone(),
        running,
        last_execution: None,
        next_run: None,
    }
}

/// Whether the (single) node with this label is greyed out.
fn is_disabled<'tree, V>(harness: &'tree Harness<'_, Fixture<V>>, label: &'tree str) -> bool {
    harness.get_by_label(label).accesskit_node().is_disabled()
}

// ---- dashboard ----

fn dashboard(state: AppState) -> Harness<'static, Fixture<DashboardView>> {
    harness(DashboardView, state, true, |view, ui, state| view.show(ui, state))
}

#[test]
fn clicking_run_now_on_a_row_asks_to_run_that_task() {
    let first = Task::new("Backup diário", "backup.ps1");
    let second = Task::new("Relatório semanal", "report.py");
    let mut state = connected();
    state.apply(
        Update::Overview(vec![overview(&first, false), overview(&second, false)]),
        Instant::now(),
    );
    let mut harness = dashboard(state);
    harness.run();

    // One "Executar agora" per row: a single-match query would panic here.
    let buttons: Vec<_> = harness.get_all_by_label(i18n::t(Common::RunNow)).collect();
    assert_eq!(buttons.len(), 2, "one run button per task");
    buttons[1].click();
    harness.run();

    assert_eq!(harness.state().commands, vec![Command::RunNow(second.id.clone())]);
}

#[test]
fn a_task_that_is_running_offers_stop_and_stop_names_the_task() {
    let busy = Task::new("Robô", "robot.bat");
    let mut state = connected();
    state.apply(Update::Overview(vec![overview(&busy, true)]), Instant::now());
    let mut harness = dashboard(state);
    harness.run();

    harness.get_by_label(i18n::t(Common::Stop)).click();
    harness.run();

    assert_eq!(harness.state().commands, vec![Command::Stop(busy.id.clone())]);
}

#[test]
fn row_buttons_are_disabled_without_a_connection() {
    let task = Task::new("Backup", "backup.ps1");
    let mut state = AppState::default();
    state.tasks = vec![overview(&task, false)];
    state.tasks_loaded = true;
    assert!(!state.is_connected());
    let mut harness = dashboard(state);
    harness.run();

    assert!(is_disabled(&harness, i18n::t(Common::RunNow)));
    assert!(is_disabled(&harness, i18n::t(Common::Edit)));
    harness.get_by_label(i18n::t(Common::RunNow)).click();
    harness.run();
    assert!(
        harness.state().commands.is_empty(),
        "a disabled button must not send anything"
    );
}

#[test]
fn deleting_asks_first_and_only_the_confirmation_sends() {
    let task = Task::new("Backup", "backup.ps1");
    let mut state = connected();
    state.apply(Update::Overview(vec![overview(&task, false)]), Instant::now());
    let mut harness = dashboard(state);
    harness.run();

    // The row's "Excluir" opens the dialog and sends nothing.
    harness.get_by_label(i18n::t(Common::Delete)).click();
    harness.run();
    assert!(harness.state().commands.is_empty(), "the first click only asks");

    // Now there are two "Excluir": the row's and the dialog's, which is drawn last.
    let delete_buttons: Vec<_> = harness.get_all_by_label(i18n::t(Common::Delete)).collect();
    delete_buttons.last().expect("the dialog's button").click();
    harness.run();
    assert_eq!(harness.state().commands, vec![Command::DeleteTask(task.id.clone())]);
}

#[test]
fn cancelling_the_delete_dialog_sends_nothing() {
    let task = Task::new("Backup", "backup.ps1");
    let mut state = connected();
    state.apply(Update::Overview(vec![overview(&task, false)]), Instant::now());
    let mut harness = dashboard(state);
    harness.run();

    harness.get_by_label(i18n::t(Common::Delete)).click();
    harness.run();
    harness.get_by_label(i18n::t(Common::Cancel)).click();
    harness.run();

    assert!(harness.state().commands.is_empty());
    assert_eq!(
        harness.get_all_by_label(i18n::t(Common::Delete)).count(),
        1,
        "the dialog is gone"
    );
}

// ---- editor ----

/// A script path that is absolute on Linux and on Windows (a literal "/tmp/x.bat" has no drive on Windows).
fn script_in_temp(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(name)
}

fn text_of(path: &std::path::Path) -> String {
    path.to_string_lossy().into_owned()
}

fn editor() -> Harness<'static, Fixture<TaskEditorView>> {
    let mut state = connected();
    state.tasks_loaded = true;
    state.go(Screen::TaskEditor { task: None });
    // The form's text fields have no accessible name (the label next to a field is a separate widget, not
    // linked to it with `labelled_by`), so kittest's name check would reject the screen, and the fields can
    // only be told apart by their order. A screen reader has the same problem: left for the user to decide.
    harness(TaskEditorView::default(), state, false, |view, ui, state| {
        view.show(ui, state)
    })
}

/// Types `text` into the `index`-th single-line field of the form (0 is the name, 1 the script path: the
/// form has no per-field accessibility labels, so the order of the fields is what identifies them).
fn type_into_field(harness: &mut Harness<'_, Fixture<TaskEditorView>>, index: usize, text: &str) {
    {
        let fields: Vec<_> = harness.get_all_by_role(Role::TextInput).collect();
        let field = fields.get(index).unwrap_or_else(|| panic!("no text field #{index}"));
        field.focus();
    }
    harness.run();
    {
        let fields: Vec<_> = harness.get_all_by_role(Role::TextInput).collect();
        fields[index].type_text(text);
    }
    harness.run();
}

#[test]
fn a_blank_new_task_cannot_be_saved() {
    let mut harness = editor();
    harness.run();

    assert!(is_disabled(&harness, i18n::t(Common::Save)));
    // The reason is on the screen, not only in the greyed button.
    harness.get_by_label(editor_text::t(editor_text::Text::FixToSave));
    assert!(harness.state().commands.is_empty());
}

#[test]
fn an_unknown_script_type_shows_its_error_and_keeps_save_off() {
    let mut harness = editor();
    harness.run();

    type_into_field(&mut harness, 0, "Backup");
    type_into_field(&mut harness, 1, &text_of(&script_in_temp("notes.txt")));

    harness.get_by_label(editor_text::t(editor_text::Text::ProblemUnknownScript));
    assert!(is_disabled(&harness, i18n::t(Common::Save)));
}

#[test]
fn fixing_the_form_enables_save_and_save_sends_the_new_task() {
    let mut harness = editor();
    harness.run();

    type_into_field(&mut harness, 0, "Backup diário");
    type_into_field(&mut harness, 1, &text_of(&script_in_temp("backup.bat")));

    assert!(
        !is_disabled(&harness, i18n::t(Common::Save)),
        "a name and a known script type are enough"
    );
    harness.get_by_label(i18n::t(Common::Save)).click();
    // Waiting for the daemon shows a spinner, which keeps asking for a redraw: draw a few frames, not "until settled".
    harness.run_steps(3);

    let [Command::CreateTask(task)] = harness.state().commands.as_slice() else {
        panic!("expected one CreateTask, got {:?}", harness.state().commands);
    };
    assert_eq!(task.name, "Backup diário");
    assert_eq!(task.script_path, script_in_temp("backup.bat"));
    harness.get_by_label(editor_text::t(editor_text::Text::Saving));
    assert!(
        harness.state().navigations.is_empty(),
        "the editor stays open until the daemon answers"
    );

    // The daemon's answer closes the editor and goes back to the list.
    let saved = task.clone();
    harness
        .state_mut()
        .state
        .apply(Update::TaskSaved(saved), Instant::now());
    harness.run_steps(3);
    assert_eq!(harness.state().navigations, vec![Screen::Dashboard]);
}

#[test]
fn save_is_off_while_the_daemon_is_unreachable_even_with_a_valid_form() {
    let mut harness = editor();
    harness.run();
    type_into_field(&mut harness, 0, "Backup");
    type_into_field(&mut harness, 1, &text_of(&script_in_temp("backup.bat")));
    assert!(!is_disabled(&harness, i18n::t(Common::Save)));

    harness.state_mut().state.connection = ConnectionState::Connecting;
    harness.run();

    assert!(is_disabled(&harness, i18n::t(Common::Save)));
    harness.get_by_label(editor_text::t(editor_text::Text::NotConnectedHint));
}

#[test]
fn cancelling_an_edited_form_asks_before_discarding() {
    let mut harness = editor();
    harness.run();
    type_into_field(&mut harness, 0, "Backup");

    harness.get_by_label(i18n::t(Common::Cancel)).click();
    harness.run();
    harness.get_by_label(editor_text::t(editor_text::Text::DiscardTitle));
    assert!(harness.state().navigations.is_empty(), "nothing is lost yet");

    harness.get_by_label(editor_text::t(editor_text::Text::Discard)).click();
    harness.run();
    assert_eq!(harness.state().navigations, vec![Screen::Dashboard]);
}

// ---- run, then follow the log ----
//
// A running execution shows a spinner and asks to be redrawn every second, so `Harness::run` (which waits
// for the screen to settle) never returns: these tests draw a fixed number of frames instead.

fn running_execution() -> Execution {
    let task = Task::new("Robô contábil", "robot.bat");
    let mut execution = Execution::new(&task, Trigger::Manual, None);
    execution.status = ExecutionStatus::Running;
    execution.started_at = Some(execution.created_at);
    execution
}

fn entry(kind: LogKind, text: &str) -> LogEntry {
    LogEntry {
        at: "2026-11-12T10:00:00Z".parse().unwrap(),
        kind,
        text: text.into(),
    }
}

/// The execution screen as it is once the user has opened `execution` and the daemon has answered with its header.
fn log_screen(execution: &Execution) -> Harness<'static, Fixture<LogScreen>> {
    let mut state = connected();
    state.go(Screen::Execution(execution.id.clone()));
    state.apply(
        Update::ExecutionLoaded {
            id: execution.id.clone(),
            execution: Some(execution.clone()),
        },
        Instant::now(),
    );
    harness(LogScreen::default(), state, true, |view, ui, state| {
        view.show(ui, state)
    })
}

/// Delivers lines to the open log the way the backend does, then draws.
fn deliver(harness: &mut Harness<'_, Fixture<LogScreen>>, id: &ExecutionId, lines: Vec<LogEntry>) {
    let fixture = harness.state_mut();
    let next_offset = fixture.state.log.as_ref().map_or(0, |log| log.next_offset) + lines.len() as u64 + 1;
    let chunk = LogChunk {
        entries: lines,
        next_offset,
        eof: false,
    };
    fixture
        .state
        .apply(Update::Log(LogUpdate::Chunk { id: id.clone(), chunk }), Instant::now());
    harness.run_steps(3);
}

#[test]
fn opening_a_run_asks_for_its_header_and_log_and_lines_show_up_as_they_arrive() {
    let execution = running_execution();
    let id = execution.id.clone();

    // What the shell sends when the user opens the execution (from the dashboard link or the history).
    let commands = connected().go(Screen::Execution(id.clone()));
    assert_eq!(
        commands,
        vec![
            Command::GetExecution(id.clone()),
            Command::FollowLog {
                id: id.clone(),
                offset: 0
            }
        ]
    );

    let mut harness = log_screen(&execution);
    harness.run_steps(3);
    harness.get_by_label(execution.task_name.as_str());
    harness.get_by_label(log_text::t(log_text::Text::NoLines));

    deliver(&mut harness, &id, vec![entry(LogKind::Stdout, "abrindo o navegador")]);
    harness.get_by_label_contains("abrindo o navegador");

    // Later lines are added to the ones already there, not shown instead of them.
    deliver(
        &mut harness,
        &id,
        vec![entry(LogKind::Stdout, "enviando para o OneDrive")],
    );
    harness.get_by_label_contains("abrindo o navegador");
    harness.get_by_label_contains("enviando para o OneDrive");
}

#[test]
fn the_error_filter_hides_stderr_lines_and_showing_them_again_brings_them_back() {
    let execution = running_execution();
    let id = execution.id.clone();
    let mut harness = log_screen(&execution);
    harness.run_steps(3);
    deliver(
        &mut harness,
        &id,
        vec![
            entry(LogKind::Stdout, "tudo certo"),
            entry(LogKind::Stderr, "falhou o upload"),
        ],
    );
    harness.get_by_label_contains("tudo certo");
    harness.get_by_label_contains("falhou o upload");

    let errors_chip = format!("{} (1)", log_text::t(log_text::Text::ShowErrors));
    harness.get_by_label(&errors_chip).click();
    harness.run_steps(3);
    harness.get_by_label_contains("tudo certo");
    assert!(
        harness.query_by_label_contains("falhou o upload").is_none(),
        "stderr is hidden"
    );

    harness.get_by_label(&errors_chip).click();
    harness.run_steps(3);
    harness.get_by_label_contains("falhou o upload");
}

#[test]
fn stop_on_a_running_execution_stops_its_task_and_back_returns_to_history() {
    let execution = running_execution();
    let mut harness = log_screen(&execution);
    harness.run_steps(3);

    harness.get_by_label(i18n::t(Common::Stop)).click();
    harness.run_steps(3);
    assert_eq!(harness.state().commands, vec![Command::Stop(execution.task_id.clone())]);

    harness.get_by_label(log_text::t(log_text::Text::Back)).click();
    harness.run_steps(3);
    assert_eq!(harness.state().navigations, vec![Screen::History]);
}

/// A running execution whose log has these lines, drawn.
fn log_with(lines: Vec<LogEntry>) -> (Execution, Harness<'static, Fixture<LogScreen>>) {
    let execution = running_execution();
    let mut harness = log_screen(&execution);
    harness.run_steps(3);
    deliver(&mut harness, &execution.id, lines);
    (execution, harness)
}

fn search_box<'a>(harness: &'a Harness<'static, Fixture<LogScreen>>) -> egui_kittest::Node<'a> {
    harness.get_by_role_and_label(Role::TextInput, log_text::t(log_text::Text::Search))
}

fn type_in_search(harness: &mut Harness<'static, Fixture<LogScreen>>, text: &str) {
    search_box(harness).focus();
    harness.run_steps(2);
    search_box(harness).type_text(text);
    harness.run_steps(3);
}

#[test]
fn searching_shows_only_the_lines_with_the_text_counts_them_and_clearing_brings_the_rest_back() {
    let (_, mut harness) = log_with(vec![
        entry(LogKind::Stdout, "Conectando ao servidor"),
        entry(LogKind::Stdout, "tudo certo"),
        entry(LogKind::Stderr, "falha no SERVIDOR"),
    ]);
    harness.get_by_label_contains("3 linhas");

    type_in_search(&mut harness, "servidor");
    harness.get_by_label_contains("Conectando ao servidor");
    harness.get_by_label_contains("falha no SERVIDOR");
    assert!(
        harness.query_by_label_contains("tudo certo").is_none(),
        "the other line is hidden"
    );
    harness.get_by_label_contains("2 de 3 linhas");

    harness.get_by_label(log_text::t(log_text::Text::ClearSearch)).click();
    harness.run_steps(3);
    harness.get_by_label_contains("tudo certo");
    harness.get_by_label_contains("3 linhas");
}

#[test]
fn a_search_with_no_match_says_so_and_a_line_that_arrives_later_is_found() {
    let (execution, mut harness) = log_with(vec![entry(LogKind::Stdout, "iniciando")]);
    type_in_search(&mut harness, "upload");
    harness.get_by_label_contains("Nenhuma linha contém “upload”.");
    harness.get_by_label_contains("0 de 1 linhas");

    deliver(
        &mut harness,
        &execution.id,
        vec![entry(LogKind::Stdout, "upload concluído")],
    );
    harness.get_by_label_contains("upload concluído");
    assert!(harness.query_by_label_contains("Nenhuma linha contém").is_none());
    harness.get_by_label_contains("1 de 2 linhas");
}

#[test]
fn ctrl_f_goes_to_the_search_box_and_escape_clears_it() {
    let (_, mut harness) = log_with(vec![entry(LogKind::Stdout, "a"), entry(LogKind::Stdout, "b")]);
    assert!(!search_box(&harness).accesskit_node().is_focused());

    harness.key_press_modifiers(Modifiers::COMMAND, Key::F);
    harness.run_steps(3);
    assert!(
        search_box(&harness).accesskit_node().is_focused(),
        "Ctrl+F focuses the search box"
    );

    search_box(&harness).type_text("b");
    harness.run_steps(3);
    assert!(harness.query_by_label_contains("1 de 2 linhas").is_some());

    harness.key_press(Key::Escape);
    harness.run_steps(3);
    assert!(
        harness.query_by_label_contains("2 linhas").is_some(),
        "Escape clears the search"
    );
    assert!(!search_box(&harness).accesskit_node().is_focused());
}

#[test]
fn reading_above_the_end_pauses_following_and_the_button_counts_new_lines_and_goes_back() {
    let lines = (0..400)
        .map(|n| entry(LogKind::Stdout, &format!("linha {n}")))
        .collect();
    let (execution, mut harness) = log_with(lines);
    let go_to_end = log_text::t(log_text::Text::GoToEnd);
    harness.get_by_label_contains("linha 399");
    assert!(
        harness.query_by_label_contains(go_to_end).is_none(),
        "at the end, nothing to go back to"
    );

    // The user reads above: scrolls up with the pointer over the log.
    harness.hover_at(egui::pos2(500.0, 400.0));
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 600.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    harness.run_steps(5);
    assert!(
        harness.query_by_label_contains(go_to_end).is_some(),
        "scrolling up shows the way back"
    );

    // Lines that come now are not followed: they are counted.
    deliver(
        &mut harness,
        &execution.id,
        vec![entry(LogKind::Stdout, "nova 1"), entry(LogKind::Stdout, "nova 2")],
    );
    harness.get_by_label(&format!("{go_to_end} (2 novas)")).click();
    harness.run_steps(5);
    harness.get_by_label_contains("nova 2");
    assert!(
        harness.query_by_label_contains(go_to_end).is_none(),
        "back at the end, following again"
    );

    // And following goes on: a line that arrives is on screen.
    deliver(&mut harness, &execution.id, vec![entry(LogKind::Stdout, "nova 3")]);
    harness.get_by_label_contains("nova 3");
}

#[test]
fn ctrl_home_and_ctrl_end_scroll_the_log_to_its_ends() {
    let lines = (0..400)
        .map(|n| entry(LogKind::Stdout, &format!("linha {n}")))
        .collect();
    let (_, mut harness) = log_with(lines);
    let go_to_end = log_text::t(log_text::Text::GoToEnd);
    harness.get_by_label_contains("linha 399");

    harness.key_press_modifiers(Modifiers::COMMAND, Key::Home);
    harness.run_steps(5);
    harness.get_by_label_contains("linha 0");
    assert!(
        harness.query_by_label_contains(go_to_end).is_some(),
        "at the start the end is far away"
    );

    harness.key_press_modifiers(Modifiers::COMMAND, Key::End);
    harness.run_steps(5);
    harness.get_by_label_contains("linha 399");
    assert!(harness.query_by_label_contains(go_to_end).is_none(), "back at the end");

    // While typing in the search box the keys belong to the box: they move its cursor, not the log.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::F);
    harness.run_steps(3);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Home);
    harness.run_steps(5);
    harness.get_by_label_contains("linha 399");
}
