//! The execution detail and live log screen (task 3.8).
//!
//! The top says what the execution was and how it went. Below it is the execution's log, which the backend
//! reads and streams as the script writes it ([`LogView`]): a toolbar (what to show, search, copy, export),
//! the lines, and a footer that counts them. The screen only draws: what it decides (whether a run can be
//! stopped, how long it has taken, what an export result says, which lines pass the filters, where a search
//! matched, whether the view follows the newest line) is done by the functions below, which need no window
//! and are tested directly.

use std::fmt::Display;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Duration as StdDuration;

use chrono::{DateTime, Duration, Local, TimeZone, Utc};
use eframe::egui::{
    self, Align2, Color32, FontId, Key, KeyboardShortcut, Margin, Modifiers, RichText, Sense, Shape, TextStyle, pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use win_scheduler_optimized_core::logs::{LogEntry, LogKind, format_entry};
use win_scheduler_optimized_core::{Execution, ExecutionId, ExecutionStatus};

use super::{Outcome, theme, ui};
use crate::backend::{Action, Command, Failure};
use crate::fmt::{self, Tone};
use crate::i18n::log_view::{Text, t};
use crate::i18n::{Text as Shared, t as shared};
use crate::state::{AppState, LogView, NoticeKind, Screen, StreamFilter};

/// Characters Windows does not allow in a file name.
const FORBIDDEN_IN_FILE_NAME: [char; 9] = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
/// Longest task name used in a suggested file name; the date follows it.
const MAX_FILE_STEM_CHARS: usize = 80;
/// How often a running execution's clock is redrawn.
const CLOCK_TICK: StdDuration = StdDuration::from_secs(1);
/// Ctrl+F: go to the search box.
const FIND: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::F);
/// The id of the search box, to take focus to it with Ctrl+F.
const SEARCH_ID: &str = "log_view_search";
/// How far from the end, in pixels, the view still counts as being at the end.
const AT_BOTTOM_TOLERANCE: f32 = 2.0;
/// The log never gets smaller than this, however much is above it.
const MIN_BODY_HEIGHT: f32 = 120.0;
/// The space between the log's border and its lines.
const BODY_MARGIN: i8 = 6;
/// The gap between two lines of the log. The theme's spacing is made for forms; a log wants more lines on screen.
const LINE_GAP: f32 = 2.0;

/// Where the next frame sends the log's scroll position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Jump {
    Start,
    End,
}

/// Whether the log is following the newest line. It follows while the user is at the end, stops when they
/// scroll up to read, and starts again when they come back to the end (by scrolling or by the button).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Follow {
    #[default]
    Following,
    /// Not at the end. `unseen` lines came since the user left it.
    Paused { unseen: usize },
}

/// What [`Follow`] becomes after a frame: at the end it follows; away from the end it pauses, and the lines
/// that came in this frame are lines the user has not seen.
pub fn next_follow(current: Follow, at_bottom: bool, new_lines: usize) -> Follow {
    if at_bottom {
        return Follow::Following;
    }
    match current {
        Follow::Following => Follow::Paused { unseen: new_lines },
        Follow::Paused { unseen } => Follow::Paused {
            unseen: unseen.saturating_add(new_lines),
        },
    }
}

/// Whether a scroll area showing `viewport` pixels of `content`, scrolled by `offset`, is at its end. Content
/// that fits the viewport is always at its end.
pub fn is_at_bottom(offset: f32, content: f32, viewport: f32) -> bool {
    offset + viewport >= content - AT_BOTTOM_TOLERANCE
}

/// The execution screen's own state. The log itself is in [`AppState::log`].
#[derive(Default)]
pub struct LogScreen {
    /// The execution the screen was showing last. When another one is open, what is kept below starts again.
    shown: Option<ExecutionId>,
    /// The highest notice id already read for `shown`.
    notice_seen: u64,
    /// The result of the last export of `shown`, until another execution is opened.
    result: Option<ExportResult>,
    /// A save dialog on its own thread, and the execution it is for. Its answer comes back on the channel.
    export: Option<(ExecutionId, Receiver<Option<PathBuf>>)>,
    rows: VisibleRows,
    follow: Follow,
    /// Scroll to an end on the next frame.
    jump: Option<Jump>,
    /// The height of the log's content in the last frame: where the end is, for a jump to it.
    content_height: f32,
}

impl LogScreen {
    pub fn show(&mut self, ui: &mut egui::Ui, state: &mut AppState) -> Outcome {
        let mut outcome = Outcome::default();
        self.follow_open_execution(state);
        self.read_notices(state);
        self.poll_export(&mut outcome);
        let connected = state.is_connected();

        // The page keeps the log clear of the window's edges; the log itself fills the rest.
        let retry = ui::page(ui, ui::FULL_WIDTH, |ui| {
            self.contents(ui, state, connected, &mut outcome)
        });
        if retry {
            for command in state.retry_log() {
                outcome.send(command);
            }
        }
        outcome
    }

    /// The screen's contents. Returns `true` when the user asks to retry following the log.
    fn contents(&mut self, ui: &mut egui::Ui, state: &mut AppState, connected: bool, outcome: &mut Outcome) -> bool {
        let Some(log) = state.log.as_mut() else {
            ui::header(ui, t(Text::Title), None, |_| {});
            ui.label(t(Text::NoExecutionOpen));
            if ui.button(t(Text::Back)).clicked() {
                outcome.goto(Screen::History);
            }
            return false;
        };

        let now = Utc::now();
        self.shortcuts(ui, log);
        title_row(ui, log, connected, outcome);
        match &log.execution {
            Some(execution) => summary(ui, execution, now),
            None if !log.missing => {
                ui.label(t(Text::Loading));
            }
            None => {}
        }
        if !connected {
            ui.label(shared(Shared::NotConnected));
        }
        if let Some(result) = &self.result {
            let color = match result {
                ExportResult::Saved { .. } => theme::tone_color(Tone::Good, ui.visuals().dark_mode),
                ExportResult::Failed(_) => theme::tone_color(Tone::Bad, ui.visuals().dark_mode),
            };
            ui.label(RichText::new(result_text(result)).color(color));
        }
        if self.export.is_some() {
            ui.label(t(Text::ExportPending));
        }
        let state_now = log_state(log);
        let retry = problem(ui, &state_now);
        self.toolbar(ui, log, connected);
        self.body(ui, log);
        footer(ui, log, self.rows.indices.len(), &state_now);
        if log
            .execution
            .as_ref()
            .is_some_and(|execution| execution.status == ExecutionStatus::Running)
        {
            // The clock of a running execution only moves when the screen is drawn again.
            ui.ctx().request_repaint_after(CLOCK_TICK);
        }
        retry
    }

    /// On the first frame for an execution, or after another one was opened, starts this screen's own
    /// state again. Notices from before the screen was shown are not its business.
    fn follow_open_execution(&mut self, state: &AppState) {
        let Some(log) = &state.log else { return };
        if self.shown.as_ref() == Some(&log.id) {
            return;
        }
        self.shown = Some(log.id.clone());
        self.notice_seen = latest_notice_id(state);
        self.result = None;
        self.export = None;
        self.rows = VisibleRows::default();
        self.follow = Follow::default();
        self.jump = None;
        self.content_height = 0.0;
    }

    /// Reads the notices that came since the last frame and keeps the export result of this execution.
    fn read_notices(&mut self, state: &AppState) {
        let Some(log) = &state.log else { return };
        for notice in state.notices_since(self.notice_seen) {
            self.notice_seen = notice.id;
            if let Some(result) = export_result(&notice.kind, &log.id) {
                self.result = Some(result);
            }
        }
    }

    /// Takes the answer of the save dialog, if it has come, and asks the backend to write the file.
    fn poll_export(&mut self, outcome: &mut Outcome) {
        let Some((_, receiver)) = &self.export else { return };
        let answer = match receiver.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return,
            // The dialog's thread ended without answering: treat it as cancelled.
            Err(TryRecvError::Disconnected) => None,
        };
        if let Some((id, _)) = self.export.take()
            && let Some(path) = answer
        {
            outcome.send(Command::ExportLog { id, path });
        }
    }

    /// Opens the save dialog on a thread of its own: it blocks until the user answers, and the UI must not wait.
    fn start_export(&mut self, ctx: &egui::Context, id: ExecutionId, file_name: String) {
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        let filter_name = t(Text::FileFilterLog);
        thread::spawn(move || {
            let picked = rfd::FileDialog::new()
                .set_file_name(file_name)
                .add_filter(filter_name, &["log", "txt"])
                .save_file();
            // If the screen was left meanwhile nobody waits for the answer, and the send just fails.
            let _ = sender.send(picked);
            ctx.request_repaint();
        });
        self.export = Some((id, receiver));
    }

    /// Ctrl+F goes to the search box; Esc in it clears the search; Ctrl+Home and Ctrl+End scroll the log (but
    /// not while typing, where they move the cursor).
    fn shortcuts(&mut self, ui: &egui::Ui, log: &mut LogView) {
        let search = egui::Id::unique(SEARCH_ID);
        let typing = ui.memory(|memory| memory.has_focus(search));
        let (find, escape, end, start) = ui.input_mut(|input| {
            (
                input.consume_shortcut(&FIND),
                typing && input.consume_key(Modifiers::NONE, Key::Escape),
                !typing && input.consume_key(Modifiers::COMMAND, Key::End),
                !typing && input.consume_key(Modifiers::COMMAND, Key::Home),
            )
        });
        if find {
            ui.memory_mut(|memory| memory.request_focus(search));
        }
        if escape {
            log.query.clear();
            ui.memory_mut(|memory| memory.surrender_focus(search));
        }
        if end {
            self.jump = Some(Jump::End);
        } else if start {
            self.jump = Some(Jump::Start);
        }
    }

    /// What to show (each kind of line, with how many there are), the search, and what to do with the lines.
    fn toolbar(&mut self, ui: &mut egui::Ui, log: &mut LogView, connected: bool) {
        let exporting = self.export.is_some();
        let file_name = log.execution.as_ref().map(|execution| {
            suggested_file_name(
                &execution.task_name,
                execution.started_at.unwrap_or(execution.created_at),
                &Local,
            )
        });
        ui.horizontal_wrapped(|ui| {
            ui.toggle_value(&mut log.streams.stdout, chip_label(Text::ShowOutput, log.counts.stdout));
            ui.toggle_value(&mut log.streams.stderr, chip_label(Text::ShowErrors, log.counts.stderr));
            ui.toggle_value(&mut log.streams.meta, chip_label(Text::ShowMeta, log.counts.meta));
            ui.add_space(8.0);

            let label = ui.label(t(Text::Search));
            ui.add(
                egui::TextEdit::singleline(&mut log.query)
                    .id(egui::Id::unique(SEARCH_ID))
                    .hint_text(t(Text::SearchHint))
                    .desired_width(220.0),
            )
            .labelled_by(label.id);
            if !log.query.is_empty() && ui.button(t(Text::ClearSearch)).clicked() {
                log.query.clear();
            }
            ui.add_space(8.0);

            if ui
                .button(shared(Shared::Copy))
                .on_hover_text(t(Text::CopyHint))
                .clicked()
            {
                ui.ctx().copy_text(log.visible_text());
            }
            let can_export = connected && !exporting && file_name.is_some();
            if ui
                .add_enabled(can_export, egui::Button::new(t(Text::ExportToFile)))
                .on_hover_text(t(Text::ExportHint))
                .clicked()
                && let Some(name) = file_name
            {
                self.start_export(ui.ctx(), log.id.clone(), name);
            }
        });
    }

    /// The lines, in a box that takes the height left less the footer's.
    fn body(&mut self, ui: &mut egui::Ui, log: &LogView) {
        let refreshed = self.rows.update(log);
        let footer_height = ui.spacing().interact_size.y;
        let height = (ui.available_height() - footer_height - ui.spacing().item_spacing.y).max(MIN_BODY_HEIGHT);
        let inner_height = (height - 2.0 * (f32::from(BODY_MARGIN) + 1.0)).max(0.0);
        let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
        let fill = ui.visuals().extreme_bg_color;

        let mut scrolled_to = None;
        egui::Frame::new()
            .fill(fill)
            .stroke(stroke)
            .corner_radius(6)
            .inner_margin(Margin::same(BODY_MARGIN))
            .show(ui, |ui| {
                ui.set_min_size(vec2(ui.available_width(), inner_height));
                if self.rows.indices.is_empty() {
                    ui.label(empty_text(log));
                    return;
                }
                scrolled_to = Some(self.lines(ui, log, inner_height));
            });

        match scrolled_to {
            Some(area) => {
                let at_bottom = is_at_bottom(
                    area.state.clamped_offset().y,
                    area.content_size.y,
                    area.inner_rect.height(),
                );
                let added = match refreshed {
                    Refresh::Appended(count) => count,
                    Refresh::Unchanged | Refresh::Rebuilt => 0,
                };
                self.content_height = area.content_size.y;
                self.follow = next_follow(self.follow, at_bottom, added);
                self.go_to_end_button(ui, area.inner_rect);
            }
            None => {
                self.follow = Follow::default();
                self.content_height = 0.0;
            }
        }
    }

    /// The scrolling list of lines. Returns what the scroll area says about where it ended up.
    fn lines(&mut self, ui: &mut egui::Ui, log: &LogView, height: f32) -> egui::scroll_area::ScrollAreaOutput<()> {
        let needle = log.needle();
        let dark = ui.visuals().dark_mode;
        let look = RowLook {
            plain: ui.visuals().text_color(),
            font: TextStyle::Monospace.resolve(ui.style()),
            highlight: theme::match_highlight(dark),
            band: theme::error_band(dark),
            dark,
        };
        // Every row has the same height, so only the rows on screen need drawing, even for a long log.
        let row_height = ui.text_style_height(&TextStyle::Monospace);
        ui.spacing_mut().item_spacing.y = LINE_GAP;
        let jump = self.jump.take();
        // egui itself keeps a view that is at the end at the end, and lets go when the user scrolls up. A jump
        // to the start has to turn that off for the frame: egui puts a stuck view back at the end after it has
        // taken the offset it was given. The next frame is not stuck any more, as the view is not at the end.
        let mut area = egui::ScrollArea::both()
            .id_salt(("log_lines", &log.id))
            .auto_shrink([false, false])
            .max_height(height)
            .stick_to_bottom(jump != Some(Jump::Start));
        match jump {
            Some(Jump::Start) => area = area.vertical_scroll_offset(0.0),
            // Past the end is the end: the offset is clamped.
            Some(Jump::End) => area = area.vertical_scroll_offset(self.content_height),
            None => {}
        }
        let visible = &self.rows.indices;
        area.show_rows(ui, row_height, visible.len(), |ui, range| {
            for &index in &visible[range] {
                if let Some(entry) = log.entries.get(index) {
                    draw_row(ui, entry, &needle, &look);
                }
            }
        })
    }

    /// While the user reads above the end, a button over the log's corner goes back to it.
    fn go_to_end_button(&mut self, ui: &egui::Ui, log_rect: egui::Rect) {
        let Follow::Paused { unseen } = self.follow else { return };
        let clicked = egui::Area::new(egui::Id::unique("log_view_to_end"))
            .order(egui::Order::Foreground)
            .pivot(Align2::RIGHT_BOTTOM)
            .fixed_pos(log_rect.right_bottom() - vec2(24.0, 16.0))
            .show(ui.ctx(), |ui| {
                ui.add(ui::primary_button(ui, &to_end_label(unseen)))
                    .on_hover_text("Ctrl+End")
                    .clicked()
            })
            .inner;
        if clicked {
            self.jump = Some(Jump::End);
            self.follow = Follow::Following;
            ui.ctx().request_repaint();
        }
    }
}

/// The colours and the font a row is drawn with.
struct RowLook {
    plain: Color32,
    font: FontId,
    /// Behind the part of a line that matches the search.
    highlight: Color32,
    /// Behind a line of the error stream, so that colour is not the only thing that sets it apart.
    band: Color32,
    dark: bool,
}

/// One line of the log: its text, the matches of the search lit up, a band behind an error, and a menu
/// to copy it.
fn draw_row(ui: &mut egui::Ui, entry: &LogEntry, needle: &str, look: &RowLook) {
    let line = line_text(entry, &Local);
    let color = line_tone(entry.kind).map_or(look.plain, |tone| theme::tone_color(tone, look.dark));
    // The text is the end of the line: what comes before it is the time and the tag.
    let prefix = line.len() - entry.text.len();
    let ranges: Vec<Range<usize>> = match_ranges(&entry.text, needle)
        .into_iter()
        .map(|range| range.start + prefix..range.end + prefix)
        .collect();
    // The band is sized once the text is placed, but must lie under it: keep its place in the paint order.
    let band = (entry.kind == LogKind::Stderr).then(|| ui.painter().add(Shape::Noop));
    // Never wrapped: a wrapped line would be taller than its row and throw the others off.
    let label = if ranges.is_empty() {
        egui::Label::new(RichText::new(line).monospace().color(color))
    } else {
        let mut job = LayoutJob::default();
        for (range, matched) in split_on_ranges(line.len(), &ranges) {
            job.append(
                &line[range],
                0.0,
                TextFormat {
                    font_id: look.font.clone(),
                    color,
                    background: if matched { look.highlight } else { Color32::TRANSPARENT },
                    ..TextFormat::default()
                },
            );
        }
        egui::Label::new(job)
    };
    let response = ui.add(label.wrap_mode(egui::TextWrapMode::Extend).sense(Sense::click()));
    if let Some(slot) = band {
        // From the text to the right edge of what is on screen, and over the gap between lines.
        let right = response.rect.right().max(ui.clip_rect().right());
        let rect = egui::Rect::from_min_max(response.rect.min, pos2(right, response.rect.max.y))
            .expand2(vec2(0.0, LINE_GAP / 2.0));
        ui.painter().set(slot, Shape::rect_filled(rect, 0.0, look.band));
    }
    response.context_menu(|ui| {
        if ui.button(t(Text::CopyLine)).clicked() {
            ui.ctx().copy_text(format_entry(entry).trim_end().to_owned());
            ui.close();
        }
    });
}

/// The top row: back, the task's name, and Stop while the run can be stopped.
fn title_row(ui: &mut egui::Ui, log: &LogView, connected: bool, outcome: &mut Outcome) {
    let (mut back, mut stop) = (false, false);
    egui::containers::Sides::new().shrink_left().truncate().show(
        ui,
        |ui| {
            back = ui.button(t(Text::Back)).clicked();
            let name = log
                .execution
                .as_ref()
                .map_or(t(Text::Title), |execution| execution.task_name.as_str());
            ui.heading(name);
        },
        |ui| {
            if let Some(execution) = &log.execution
                && can_stop(execution.status)
            {
                stop = ui
                    .add_enabled(connected, egui::Button::new(shared(Shared::Stop)))
                    .clicked();
            }
        },
    );
    if back {
        outcome.goto(Screen::History);
    }
    if stop && let Some(execution) = &log.execution {
        // The backend stops every queued and running execution of the task, not only this one.
        outcome.send(Command::Stop(execution.task_id.clone()));
    }
}

/// The execution at a glance: status, how long, exit code, and what went wrong. The rest is under "Detalhes".
fn summary(ui: &mut egui::Ui, execution: &Execution, now: DateTime<Utc>) {
    let dark = ui.visuals().dark_mode;
    ui.horizontal_wrapped(|ui| {
        ui.label(theme::status_text(ui, execution.status).strong());
        for part in summary_parts(execution, now) {
            ui.weak("·");
            ui.label(part);
        }
    });
    if let Some(reason) = &execution.failure_reason {
        let bad = theme::tone_color(Tone::Bad, dark);
        ui.label(
            RichText::new(format!("{}: {reason}", t(Text::FailureReason)))
                .strong()
                .color(bad),
        );
    }
    if execution.log_truncated {
        let warn = theme::tone_color(Tone::Warn, dark);
        ui.label(RichText::new(t(Text::LogTruncated)).color(warn));
    }
    egui::CollapsingHeader::new(t(Text::Details))
        .id_salt("log_header_details")
        .default_open(false)
        .show(ui, |ui| {
            egui::Grid::new("log_header_details_grid")
                .num_columns(2)
                .spacing([16.0, 4.0])
                .show(ui, |ui| {
                    for (label, value) in detail_rows(execution, now, &Local) {
                        ui.label(t(label));
                        ui.label(value);
                        ui.end_row();
                    }
                });
        });
}

/// What went wrong with following the log, above it, with a retry when a retry can help. Returns `true` when
/// the user asks for the retry.
fn problem(ui: &mut egui::Ui, state: &LogState) -> bool {
    let bad = theme::tone_color(Tone::Bad, ui.visuals().dark_mode);
    match state {
        LogState::Failed(_) => {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(state_text(state)).color(bad));
                ui.button(t(Text::RetryFollowing)).clicked()
            })
            .inner
        }
        LogState::Missing => {
            ui.label(RichText::new(state_text(state)).color(bad));
            false
        }
        LogState::Finished | LogState::Live => false,
    }
}

/// Under the log, on one line: how many lines it has, how many are errors, whether it is still followed, and
/// whether lines left the screen.
fn footer(ui: &mut egui::Ui, log: &LogView, shown: usize, state: &LogState) {
    let text = footer_text(log, shown, state);
    let normal = ui.visuals().text_color();
    let warn = theme::tone_color(Tone::Warn, ui.visuals().dark_mode);
    let font = TextStyle::Body.resolve(ui.style());
    let mut job = LayoutJob::default();
    let format = |color| TextFormat {
        font_id: font.clone(),
        color,
        ..TextFormat::default()
    };
    job.append(&text.main, 0.0, format(normal));
    if let Some(dropped) = &text.dropped {
        job.append(" · ", 0.0, format(normal));
        job.append(dropped, 0.0, format(warn));
    }
    ui.horizontal(|ui| {
        if *state == LogState::Live {
            ui.spinner();
        }
        let label = ui.add(egui::Label::new(job).truncate());
        if log.dropped > 0 {
            label.on_hover_text(dropped_text(log.dropped));
        }
    });
}

// ---- rules: no window needed ----

/// How long an execution has run, or ran. `None` before it started (still queued). A running one counts up
/// to `now`. Never negative: a clock that moved back reads as no time.
pub fn elapsed(execution: &Execution, now: DateTime<Utc>) -> Option<Duration> {
    let started = execution.started_at?;
    let span = match execution.finished_at {
        Some(_) => execution.duration()?,
        None => now - started,
    };
    Some(span.max(Duration::zero()))
}

/// [`elapsed`] as text, or the "no value" mark while queued.
pub fn duration_text(execution: &Execution, now: DateTime<Utc>) -> String {
    match elapsed(execution, now) {
        Some(span) => fmt::duration(span),
        None => t(Text::NoValue).to_owned(),
    }
}

/// `<task>-<date>.log`, for the save dialog. Characters Windows forbids become `_`, the name is cut to a
/// reasonable length, and a task with no usable name falls back to a fixed word.
pub fn suggested_file_name<Tz>(task_name: &str, at: DateTime<Utc>, zone: &Tz) -> String
where
    Tz: TimeZone,
    Tz::Offset: Display,
{
    let cleaned: String = task_name
        .chars()
        .map(|c| {
            if FORBIDDEN_IN_FILE_NAME.contains(&c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .take(MAX_FILE_STEM_CHARS)
        .collect();
    // Windows does not accept a name that ends in a dot or a space.
    let stem = cleaned.trim_matches(|c: char| c == '.' || c.is_whitespace());
    let stem = if stem.is_empty() {
        t(Text::DefaultFileName)
    } else {
        stem
    };
    let date = at.with_timezone(zone).format("%Y-%m-%d_%H-%M-%S");
    format!("{stem}-{date}.log")
}

/// The colour of a log line by where it came from. `None` is the normal text colour: the script's own
/// output is not coloured, so that a red line can only mean an error stream.
pub fn line_tone(kind: LogKind) -> Option<Tone> {
    match kind {
        LogKind::Stdout => None,
        LogKind::Stderr => Some(Tone::Bad),
        LogKind::Meta => Some(Tone::Neutral),
    }
}

/// The tag that marks where a line came from, as in the plain-text export.
const fn kind_tag(kind: LogKind) -> &'static str {
    match kind {
        LogKind::Stdout => "OUT",
        LogKind::Stderr => "ERR",
        LogKind::Meta => "---",
    }
}

/// One line on screen: time, origin, text. Never empty, even for a blank line of the script, because the
/// time and the tag come first.
pub fn line_text<Tz>(entry: &LogEntry, zone: &Tz) -> String
where
    Tz: TimeZone,
    Tz::Offset: Display,
{
    format!(
        "{} {} {}",
        fmt::log_time(entry.at, zone),
        kind_tag(entry.kind),
        entry.text
    )
}

/// What the status line of the log says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogState {
    /// The daemon has no such execution.
    Missing,
    /// Following failed; the message is shown with a retry.
    Failed(String),
    /// The execution is over and its whole log has been read.
    Finished,
    /// Still being followed.
    Live,
}

/// Which state the log is in. A missing execution comes first; a failure hides whether the log had finished.
pub fn log_state(log: &LogView) -> LogState {
    if log.missing {
        LogState::Missing
    } else if let Some(failure) = &log.failure {
        LogState::Failed(failure_text(failure))
    } else if log.finished {
        LogState::Finished
    } else {
        LogState::Live
    }
}

pub fn state_text(state: &LogState) -> String {
    match state {
        LogState::Missing => t(Text::NotFound).to_owned(),
        LogState::Failed(message) => message.clone(),
        LogState::Finished => t(Text::Complete).to_owned(),
        LogState::Live => t(Text::Live).to_owned(),
    }
}

/// A failure in words. The daemon's own message is in English, but it is the only one there is.
pub fn failure_text(failure: &Failure) -> String {
    match failure {
        Failure::NotConnected => shared(Shared::NotConnected).to_owned(),
        Failure::Remote { message, .. } => message.clone(),
        Failure::Other(message) => message.clone(),
    }
}

/// Only a run that has not finished can be stopped.
pub fn can_stop(status: ExecutionStatus) -> bool {
    matches!(status, ExecutionStatus::Queued | ExecutionStatus::Running)
}

/// The result of a save of this screen's log, as the screen shows it.
#[derive(Debug, Clone, PartialEq)]
pub enum ExportResult {
    Saved { path: PathBuf, bytes: u64 },
    Failed(String),
}

/// What a notice says about the export of `log`. Exports of other executions, and notices of other kinds,
/// say nothing to this screen.
pub fn export_result(kind: &NoticeKind, log: &ExecutionId) -> Option<ExportResult> {
    match kind {
        NoticeKind::Exported { id, path, bytes } if id == log => Some(ExportResult::Saved {
            path: path.clone(),
            bytes: *bytes,
        }),
        NoticeKind::Error {
            action: Action::ExportLog,
            failure,
        } => Some(ExportResult::Failed(failure_text(failure))),
        _ => None,
    }
}

pub fn result_text(result: &ExportResult) -> String {
    match result {
        ExportResult::Saved { path, bytes } => fill(
            t(Text::Exported),
            &[("{path}", path.display().to_string()), ("{size}", fmt::bytes(*bytes))],
        ),
        ExportResult::Failed(reason) => fill(t(Text::ExportFailed), &[("{reason}", reason.clone())]),
    }
}

fn dropped_text(count: usize) -> String {
    fill(t(Text::DroppedLines), &[("{count}", count.to_string())])
}

/// The header rows: label and value. Status, failure reason and truncation are drawn apart, because they
/// have their own colours.
pub fn detail_rows<Tz>(execution: &Execution, now: DateTime<Utc>, zone: &Tz) -> Vec<(Text, String)>
where
    Tz: TimeZone,
    Tz::Offset: Display,
{
    let when = |at: Option<DateTime<Utc>>| match at {
        Some(at) => fmt::date_time(at, zone),
        None => t(Text::NoValue).to_owned(),
    };
    let mut rows = vec![(Text::Trigger, fmt::trigger_label(execution.trigger).to_owned())];
    if let Some(slot) = execution.scheduled_for {
        rows.push((Text::ScheduledFor, fmt::date_time(slot, zone)));
    }
    rows.push((Text::Started, when(execution.started_at)));
    rows.push((Text::Finished, when(execution.finished_at)));
    rows.push((Text::Duration, duration_text(execution, now)));
    rows.push((
        Text::ExitCode,
        match execution.exit_code {
            Some(code) => code.to_string(),
            None => t(Text::NoValue).to_owned(),
        },
    ));
    rows.push((Text::LogSize, fmt::bytes(execution.log_bytes)));
    rows
}

/// Replaces each `{name}` in `template` with its value.
fn fill(template: &str, values: &[(&str, String)]) -> String {
    values
        .iter()
        .fold(template.to_owned(), |text, (key, value)| text.replace(key, value))
}

fn latest_notice_id(state: &AppState) -> u64 {
    state.notices_since(0).last().map_or(0, |notice| notice.id)
}

/// The label of a "show this kind of line" button, with how many such lines there are.
fn chip_label(text: Text, count: usize) -> String {
    format!("{} ({})", t(text), fmt::count(count))
}

/// The text of the button that goes back to the end of the log, with the lines that came while it was away.
pub fn to_end_label(unseen: usize) -> String {
    match unseen {
        0 => t(Text::GoToEnd).to_owned(),
        1 => t(Text::GoToEndNewOne).to_owned(),
        count => fill(t(Text::GoToEndNew), &[("{count}", fmt::count(count))]),
    }
}

/// What the log area says when it has no line to show.
fn empty_text(log: &LogView) -> String {
    if log.entries.is_empty() {
        t(Text::NoLines).to_owned()
    } else if !log.needle().is_empty() {
        fill(t(Text::NoLinesSearch), &[("{query}", log.query.trim().to_owned())])
    } else {
        t(Text::NoLinesMatch).to_owned()
    }
}

/// The facts after the status in the summary: how long it ran and the exit code, when there is one.
pub fn summary_parts(execution: &Execution, now: DateTime<Utc>) -> Vec<String> {
    let mut parts = vec![duration_text(execution, now)];
    if let Some(code) = execution.exit_code {
        parts.push(format!("{}: {code}", t(Text::ExitCode)));
    }
    parts
}

/// The footer, as text: the main part, and apart from it the warning that lines left the screen (which is
/// drawn in another colour).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FooterText {
    pub main: String,
    pub dropped: Option<String>,
}

/// What the footer says, given how many lines `log` shows now. With a filter or a search on it reads
/// "8 de 1.234 linhas". The state (followed live, complete) is there only when it is not a problem; a problem
/// has its own place above the log.
pub fn footer_text(log: &LogView, shown: usize, state: &LogState) -> FooterText {
    let total = log.entries.len();
    let mut parts = vec![if shown != total {
        fill(
            t(Text::LinesOf),
            &[("{shown}", fmt::count(shown)), ("{total}", fmt::count(total))],
        )
    } else if total == 1 {
        t(Text::LineOne).to_owned()
    } else {
        fill(t(Text::Lines), &[("{count}", fmt::count(total))])
    }];
    match log.counts.stderr {
        0 => {}
        1 => parts.push(t(Text::ErrorOne).to_owned()),
        count => parts.push(fill(t(Text::Errors), &[("{count}", fmt::count(count))])),
    }
    if matches!(state, LogState::Live | LogState::Finished) {
        parts.push(state_text(state));
    }
    let dropped = (log.dropped > 0).then(|| {
        let text = if log.needle().is_empty() {
            Text::DroppedShort
        } else {
            Text::DroppedSearch
        };
        fill(t(text), &[("{count}", fmt::count(log.dropped))])
    });
    FooterText {
        main: parts.join(" · "),
        dropped,
    }
}

/// Where `needle` (already folded, see [`fold_case`](crate::state::fold_case)) occurs in `text`, ignoring
/// case, as byte ranges of `text`. No overlaps; an empty needle matches nothing.
pub fn match_ranges(text: &str, needle: &str) -> Vec<Range<usize>> {
    if needle.is_empty() {
        return Vec::new();
    }
    // The folded text, and for each of its bytes the character of `text` it came from.
    let mut folded = String::with_capacity(text.len());
    let mut starts = Vec::with_capacity(text.len());
    let mut ends = Vec::with_capacity(text.len());
    for (start, c) in text.char_indices() {
        let end = start + c.len_utf8();
        for lower in c.to_lowercase() {
            folded.push(lower);
            for _ in 0..lower.len_utf8() {
                starts.push(start);
                ends.push(end);
            }
        }
    }
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for (at, found) in folded.match_indices(needle) {
        let floor = ranges.last().map_or(0, |last| last.end);
        let range = starts[at].max(floor)..ends[at + found.len() - 1];
        if range.start < range.end {
            ranges.push(range);
        }
    }
    ranges
}

/// Cuts a line of `len` bytes into consecutive pieces, each marked as inside one of `ranges` (sorted, not
/// overlapping, within the line) or not. Together the pieces are the whole line.
pub fn split_on_ranges(len: usize, ranges: &[Range<usize>]) -> Vec<(Range<usize>, bool)> {
    let mut pieces = Vec::with_capacity(ranges.len() * 2 + 1);
    let mut at = 0;
    for range in ranges {
        if range.start > at {
            pieces.push((at..range.start, false));
        }
        pieces.push((range.clone(), true));
        at = range.end;
    }
    if at < len {
        pieces.push((at..len, false));
    }
    pieces
}

/// How a refresh of [`VisibleRows`] found the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refresh {
    /// Nothing the rows depend on had changed.
    Unchanged,
    /// Only lines had come (and perhaps old ones left): the rows were brought up to date from the new lines.
    /// The number is how many rows they added. It is counted, not worked out from the length: at the cap as
    /// many rows leave at the front as arrive at the end, and the length hardly moves.
    Appended(usize),
    /// A filter or the search changed, or another log is open: the rows were built again from scratch.
    Rebuilt,
}

/// The indices, into `LogView::entries`, of the lines the stream filter and the search let through. Kept between
/// frames: rebuilding walks the whole log, so it happens only when what they depend on has changed. When
/// only lines came, only they are looked at.
#[derive(Default)]
struct VisibleRows {
    key: Option<RowsKey>,
    indices: Vec<usize>,
}

#[derive(PartialEq)]
struct RowsKey {
    /// Another log can have as many lines as this one, so the id is part of the key too.
    id: ExecutionId,
    len: usize,
    dropped: usize,
    streams: StreamFilter,
    /// The folded search text.
    needle: String,
}

impl VisibleRows {
    /// Brings the rows up to date and says how.
    fn update(&mut self, log: &LogView) -> Refresh {
        let key = RowsKey {
            id: log.id.clone(),
            len: log.entries.len(),
            dropped: log.dropped,
            streams: log.streams,
            needle: log.needle(),
        };
        let Some(old) = &self.key else {
            return self.rebuild(log, key);
        };
        if *old == key {
            return Refresh::Unchanged;
        }
        // Lines that left the front moved every index down by as many; lines that came are at the end.
        let same_view = old.id == key.id && old.streams == key.streams && old.needle == key.needle;
        let shifted = key.dropped.saturating_sub(old.dropped);
        if !same_view || key.dropped < old.dropped || shifted > old.len || key.len + shifted < old.len {
            return self.rebuild(log, key);
        }
        let first_new = old.len - shifted;
        let gone = self.indices.partition_point(|&index| index < shifted);
        self.indices.drain(..gone);
        for index in &mut self.indices {
            *index -= shifted;
        }
        let before = self.indices.len();
        for (index, entry) in log.entries.iter().enumerate().skip(first_new) {
            if log.passes(entry, &key.needle) {
                self.indices.push(index);
            }
        }
        self.key = Some(key);
        Refresh::Appended(self.indices.len() - before)
    }

    fn rebuild(&mut self, log: &LogView, key: RowsKey) -> Refresh {
        self.indices = log
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| log.passes(entry, &key.needle))
            .map(|(index, _)| index)
            .collect();
        self.key = Some(key);
        Refresh::Rebuilt
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, TimeZone, Utc};
    use std::time::Instant;

    use win_scheduler_optimized_core::{Task, Trigger};

    use super::*;
    use crate::backend::{ConnectionState, LogUpdate, Update};
    use crate::state::MAX_LOG_ENTRIES;
    use crate::views::testing::frame;
    use win_scheduler_optimized_core::logs::LogChunk;

    fn t0() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, 12, 10, 0, 0).unwrap()
    }

    fn run(status: ExecutionStatus, started: Option<DateTime<Utc>>, finished: Option<DateTime<Utc>>) -> Execution {
        let mut execution = Execution::new(&Task::new("Backup noturno", "backup.ps1"), Trigger::Manual, None);
        execution.status = status;
        execution.started_at = started;
        execution.finished_at = finished;
        execution
    }

    fn entry(kind: LogKind, text: &str) -> LogEntry {
        LogEntry {
            at: t0(),
            kind,
            text: text.into(),
        }
    }

    /// A state with `id` open on its execution screen.
    fn open(id: &ExecutionId) -> AppState {
        let mut state = AppState::default();
        state.connection = ConnectionState::Connected {
            version: "0.1.0".into(),
            protocol: 2,
        };
        state.go(Screen::Execution(id.clone()));
        state
    }

    /// Appends lines to the open log, the way the backend delivers them.
    fn feed(state: &mut AppState, id: &ExecutionId, entries: Vec<LogEntry>) {
        let chunk = LogChunk {
            next_offset: state.log.as_ref().map_or(0, |log| log.next_offset) + entries.len() as u64 + 1,
            entries,
            eof: true,
        };
        state.apply(Update::Log(LogUpdate::Chunk { id: id.clone(), chunk }), Instant::now());
    }

    fn set_header(state: &mut AppState, execution: Execution) {
        let id = execution.id.clone();
        state.apply(
            Update::ExecutionLoaded {
                id,
                execution: Some(execution),
            },
            Instant::now(),
        );
    }

    // ---- rules ----

    #[test]
    fn a_concluded_run_shows_the_time_it_recorded_whatever_the_clock_says() {
        let execution = run(
            ExecutionStatus::Success,
            Some(t0()),
            Some(t0() + Duration::milliseconds(4_200)),
        );
        assert_eq!(duration_text(&execution, t0() + Duration::hours(1)), "4,2 s");
    }

    #[test]
    fn a_running_run_counts_up_to_now() {
        let execution = run(ExecutionStatus::Running, Some(t0()), None);
        assert_eq!(duration_text(&execution, t0() + Duration::seconds(75)), "1 min 15 s");
    }

    #[test]
    fn a_queued_run_has_no_time_yet() {
        let execution = run(ExecutionStatus::Queued, None, None);
        assert_eq!(duration_text(&execution, t0()), t(Text::NoValue));
        assert_eq!(elapsed(&execution, t0()), None);
    }

    #[test]
    fn a_clock_that_moved_back_reads_as_zero_not_negative() {
        let running = run(ExecutionStatus::Running, Some(t0()), None);
        assert_eq!(duration_text(&running, t0() - Duration::seconds(5)), "0 ms");
    }

    #[test]
    fn the_suggested_name_has_no_character_windows_forbids() {
        assert_eq!(
            suggested_file_name("Backup: noturno/2?", t0(), &Utc),
            "Backup_ noturno_2_-2026-11-12_10-00-00.log"
        );
        assert_eq!(suggested_file_name("a\tb", t0(), &Utc), "a_b-2026-11-12_10-00-00.log");
    }

    #[test]
    fn the_suggested_name_falls_back_when_the_task_has_no_usable_name() {
        let fallback = t(Text::DefaultFileName);
        assert_eq!(
            suggested_file_name("", t0(), &Utc),
            format!("{fallback}-2026-11-12_10-00-00.log")
        );
        assert_eq!(
            suggested_file_name("...  ", t0(), &Utc),
            format!("{fallback}-2026-11-12_10-00-00.log")
        );
    }

    #[test]
    fn the_suggested_name_drops_trailing_dots_and_spaces_and_caps_the_length() {
        assert_eq!(
            suggested_file_name("Relatório. ", t0(), &Utc),
            "Relatório-2026-11-12_10-00-00.log"
        );
        let long = "a".repeat(200);
        let name = suggested_file_name(&long, t0(), &Utc);
        let stem = name.strip_suffix("-2026-11-12_10-00-00.log").unwrap();
        assert_eq!(stem.chars().count(), MAX_FILE_STEM_CHARS);
    }

    #[test]
    fn an_error_stream_is_red_and_meta_is_neutral_and_script_output_is_plain() {
        assert_eq!(line_tone(LogKind::Stdout), None);
        assert_eq!(line_tone(LogKind::Stderr), Some(Tone::Bad));
        assert_eq!(line_tone(LogKind::Meta), Some(Tone::Neutral));
    }

    #[test]
    fn a_blank_line_still_has_its_time_and_tag() {
        let line = line_text(&entry(LogKind::Stdout, ""), &Utc);
        assert_eq!(line, "10:00:00.000 OUT ");
        assert!(!line.trim().is_empty());
    }

    #[test]
    fn only_a_queued_or_running_run_can_be_stopped() {
        assert!(can_stop(ExecutionStatus::Queued));
        assert!(can_stop(ExecutionStatus::Running));
        for status in [
            ExecutionStatus::Success,
            ExecutionStatus::Failed,
            ExecutionStatus::Interrupted,
            ExecutionStatus::Skipped,
        ] {
            assert!(!can_stop(status), "{status:?}");
        }
    }

    #[test]
    fn the_rows_on_screen_are_rebuilt_only_when_a_filter_changes_and_extended_when_lines_come() {
        let id = ExecutionId::new();
        let mut state = open(&id);
        feed(
            &mut state,
            &id,
            vec![
                entry(LogKind::Stdout, "a"),
                entry(LogKind::Stderr, "b"),
                entry(LogKind::Meta, "c"),
                entry(LogKind::Stdout, "d"),
            ],
        );
        let mut rows = VisibleRows::default();
        let log = state.log.as_ref().unwrap();
        assert_eq!(rows.update(log), Refresh::Rebuilt, "the first frame builds the rows");
        assert_eq!(rows.indices, [0, 1, 2, 3]);
        assert_eq!(
            rows.update(log),
            Refresh::Unchanged,
            "an unchanged log is not walked again"
        );

        state.log.as_mut().unwrap().streams.stderr = false;
        assert_eq!(rows.update(state.log.as_ref().unwrap()), Refresh::Rebuilt);
        assert_eq!(rows.indices, [0, 2, 3]);
        assert_eq!(rows.update(state.log.as_ref().unwrap()), Refresh::Unchanged);

        feed(
            &mut state,
            &id,
            vec![entry(LogKind::Stdout, "e"), entry(LogKind::Stderr, "f")],
        );
        assert_eq!(
            rows.update(state.log.as_ref().unwrap()),
            Refresh::Appended(1),
            "new lines are looked at, the old ones are not; the hidden error line does not count"
        );
        assert_eq!(rows.indices, [0, 2, 3, 4], "the new error line is hidden by the filter");
    }

    #[test]
    fn the_search_is_part_of_the_rows_key() {
        let id = ExecutionId::new();
        let mut state = open(&id);
        feed(
            &mut state,
            &id,
            vec![
                entry(LogKind::Stdout, "Conectado"),
                entry(LogKind::Stdout, "tudo certo"),
                entry(LogKind::Stderr, "CONEXÃO perdida"),
            ],
        );
        let mut rows = VisibleRows::default();
        rows.update(state.log.as_ref().unwrap());
        assert_eq!(rows.indices, [0, 1, 2]);

        state.log.as_mut().unwrap().query = "con".into();
        assert_eq!(rows.update(state.log.as_ref().unwrap()), Refresh::Rebuilt);
        assert_eq!(rows.indices, [0, 2]);

        // A different search that keeps the same lines is still another key.
        state.log.as_mut().unwrap().query = "conex".into();
        assert_eq!(rows.update(state.log.as_ref().unwrap()), Refresh::Rebuilt);
        assert_eq!(rows.indices, [2]);

        // Spaces around the query do not change what it looks for.
        state.log.as_mut().unwrap().query = " conex ".into();
        assert_eq!(rows.update(state.log.as_ref().unwrap()), Refresh::Unchanged);

        state.log.as_mut().unwrap().query.clear();
        assert_eq!(rows.update(state.log.as_ref().unwrap()), Refresh::Rebuilt);
        assert_eq!(rows.indices, [0, 1, 2]);
    }

    #[test]
    fn extending_the_rows_gives_what_building_them_again_would_even_when_old_lines_leave() {
        let id = ExecutionId::new();
        let mut state = open(&id);
        let batch = |from: usize, count: usize| -> Vec<LogEntry> {
            (from..from + count)
                .map(|n| match n % 4 {
                    0 => entry(LogKind::Stderr, &format!("erro {n}")),
                    1 => entry(LogKind::Meta, &format!("meta {n}")),
                    _ => entry(LogKind::Stdout, &format!("saida {n}")),
                })
                .collect()
        };
        for query in ["", "erro"] {
            for stderr in [true, false] {
                let id = ExecutionId::new();
                state.go(Screen::Dashboard);
                state.go(Screen::Execution(id.clone()));
                {
                    let log = state.log.as_mut().unwrap();
                    log.query = query.into();
                    log.streams.stderr = stderr;
                }
                let mut incremental = VisibleRows::default();
                let mut sent = 0;
                // Enough lines to pass the cap, in uneven batches, so that old lines leave in some of them.
                for count in [10, 7, MAX_LOG_ENTRIES, 3, 1, 5_000, 20] {
                    let (len_before, dropped_before) = {
                        let log = state.log.as_ref().unwrap();
                        (log.entries.len(), log.dropped)
                    };
                    feed(&mut state, &id, batch(sent, count));
                    sent += count;
                    let log = state.log.as_ref().unwrap();
                    let refreshed = incremental.update(log);
                    let mut fresh = VisibleRows::default();
                    fresh.update(log);
                    assert_eq!(
                        incremental.indices, fresh.indices,
                        "query {query:?}, stderr {stderr}, sent {sent}"
                    );
                    if let Refresh::Appended(added) = refreshed {
                        // The rows that came are the ones past the lines that were there before (less those
                        // that left).
                        let first_new = len_before - (log.dropped - dropped_before);
                        let expected = fresh.indices.iter().filter(|&&index| index >= first_new).count();
                        assert_eq!(added, expected, "query {query:?}, stderr {stderr}, sent {sent}");
                    }
                }
                assert!(state.log.as_ref().unwrap().dropped > 0, "the cap was reached");
            }
        }
    }

    #[test]
    fn another_log_with_as_many_lines_is_not_mistaken_for_the_same_rows() {
        let first = ExecutionId::new();
        let mut state = open(&first);
        feed(&mut state, &first, vec![entry(LogKind::Stdout, "x")]);
        let mut rows = VisibleRows::default();
        rows.update(state.log.as_ref().unwrap());

        let second = ExecutionId::new();
        state.go(Screen::Dashboard);
        state.go(Screen::Execution(second.clone()));
        feed(&mut state, &second, vec![entry(LogKind::Stdout, "y")]);
        assert_eq!(rows.update(state.log.as_ref().unwrap()), Refresh::Rebuilt);
    }

    // ---- search, follow, footer ----

    #[test]
    fn a_search_finds_every_occurrence_ignoring_case_and_reports_where_in_the_original() {
        assert_eq!(match_ranges("Erro: erro ERRO", "erro"), [0..4, 6..10, 11..15]);
        assert_eq!(match_ranges("sem nada", "erro"), Vec::<Range<usize>>::new());
        assert_eq!(match_ranges("qualquer", ""), Vec::<Range<usize>>::new());
        // Accented letters count as one letter, and the ranges are in bytes of the original text.
        let text = "Operação concluída";
        let found = match_ranges(text, "ção");
        assert_eq!(found.len(), 1);
        assert_eq!(&text[found[0].clone()], "ção");
        // Matches do not overlap.
        assert_eq!(match_ranges("aaaa", "aa"), [0..2, 2..4]);
    }

    #[test]
    fn a_letter_that_changes_size_when_folded_is_still_cut_at_a_character_boundary() {
        // Lower-casing 'İ' (U+0130) gives two characters, of different size than the original.
        let text = "xİy";
        for needle in ["i", "y", "x"] {
            for range in match_ranges(text, needle) {
                assert!(text.is_char_boundary(range.start) && text.is_char_boundary(range.end));
            }
        }
        let found = match_ranges(text, "y");
        assert_eq!(&text[found[0].clone()], "y");
    }

    #[test]
    fn a_line_is_cut_into_pieces_that_make_the_whole_line() {
        let pieces = split_on_ranges(10, &[2..4, 4..5, 8..10]);
        assert_eq!(
            pieces,
            [(0..2, false), (2..4, true), (4..5, true), (5..8, false), (8..10, true)]
        );
        assert_eq!(split_on_ranges(3, &[]), [(0..3, false)]);
        assert_eq!(split_on_ranges(0, &[]), []);
        let covered: usize = pieces.iter().map(|(range, _)| range.len()).sum();
        assert_eq!(covered, 10);
    }

    #[test]
    fn following_pauses_when_the_user_leaves_the_end_and_counts_what_comes_meanwhile() {
        use Follow::{Following, Paused};
        assert_eq!(
            next_follow(Following, true, 5),
            Following,
            "at the end, lines are seen as they come"
        );
        assert_eq!(next_follow(Following, false, 0), Paused { unseen: 0 }, "scrolled up");
        assert_eq!(next_follow(Paused { unseen: 0 }, false, 3), Paused { unseen: 3 });
        assert_eq!(next_follow(Paused { unseen: 3 }, false, 4), Paused { unseen: 7 });
        assert_eq!(next_follow(Paused { unseen: 7 }, true, 0), Following, "back at the end");
        assert_eq!(
            next_follow(Paused { unseen: usize::MAX }, false, 1),
            Paused { unseen: usize::MAX }
        );
    }

    #[test]
    fn the_end_is_reached_within_a_couple_of_pixels_and_short_content_is_always_at_it() {
        assert!(is_at_bottom(600.0, 1_000.0, 400.0));
        assert!(is_at_bottom(598.5, 1_000.0, 400.0));
        assert!(!is_at_bottom(590.0, 1_000.0, 400.0));
        assert!(is_at_bottom(0.0, 200.0, 400.0), "the content fits the viewport");
        assert!(is_at_bottom(0.0, 0.0, 0.0));
    }

    #[test]
    fn the_go_to_end_button_says_how_many_lines_came() {
        assert_eq!(to_end_label(0), "Ir para o fim");
        assert_eq!(to_end_label(1), "Ir para o fim (1 nova)");
        assert_eq!(to_end_label(12), "Ir para o fim (12 novas)");
        assert_eq!(to_end_label(1_234), "Ir para o fim (1.234 novas)");
    }

    #[test]
    fn the_footer_counts_lines_and_errors_and_says_how_many_of_them_a_search_shows() {
        let id = ExecutionId::new();
        let mut state = open(&id);
        feed(&mut state, &id, vec![entry(LogKind::Stdout, "a")]);
        let log = state.log.as_ref().unwrap();
        assert_eq!(
            footer_text(log, 1, &LogState::Live).main,
            "1 linha · acompanhando ao vivo"
        );

        let lines: Vec<_> = (0..1_233)
            .map(|n| {
                if n < 11 {
                    entry(LogKind::Stderr, "falha")
                } else {
                    entry(LogKind::Stdout, "ok")
                }
            })
            .collect();
        feed(&mut state, &id, lines);
        let log = state.log.as_ref().unwrap();
        assert_eq!(log.entries.len(), 1_234);
        assert_eq!(
            footer_text(log, 1_234, &LogState::Finished).main,
            "1.234 linhas · 11 erros · log completo"
        );
        assert_eq!(
            footer_text(log, 8, &LogState::Live).main,
            "8 de 1.234 linhas · 11 erros · acompanhando ao vivo"
        );

        // One error reads in the singular. A problem is shown above the log, not in the footer.
        let other = ExecutionId::new();
        let mut state = open(&other);
        feed(
            &mut state,
            &other,
            vec![entry(LogKind::Stderr, "x"), entry(LogKind::Stdout, "y")],
        );
        let log = state.log.as_ref().unwrap();
        assert_eq!(
            footer_text(log, 2, &LogState::Failed("x".into())).main,
            "2 linhas · 1 erro"
        );
        assert_eq!(footer_text(log, 2, &LogState::Missing).main, "2 linhas · 1 erro");
    }

    #[test]
    fn the_footer_warns_that_old_lines_left_and_that_a_search_cannot_see_them() {
        let id = ExecutionId::new();
        let mut state = open(&id);
        feed(&mut state, &id, vec![entry(LogKind::Stdout, "a")]);
        let log = state.log.as_mut().unwrap();
        assert_eq!(footer_text(log, 1, &LogState::Live).dropped, None);

        log.dropped = 12_345;
        assert_eq!(
            footer_text(log, 1, &LogState::Live).dropped.as_deref(),
            Some("12.345 linhas antigas fora da tela")
        );
        log.query = "a".into();
        let warning = footer_text(log, 1, &LogState::Live).dropped.unwrap();
        assert!(warning.contains("12.345") && warning.contains("busca"), "{warning}");
    }

    #[test]
    fn the_empty_log_says_why_it_is_empty() {
        let id = ExecutionId::new();
        let mut state = open(&id);
        assert_eq!(empty_text(state.log.as_ref().unwrap()), t(Text::NoLines));

        feed(&mut state, &id, vec![entry(LogKind::Stdout, "a")]);
        let log = state.log.as_mut().unwrap();
        log.streams.stdout = false;
        assert_eq!(empty_text(log), t(Text::NoLinesMatch));

        log.query = " zzz ".into();
        assert_eq!(empty_text(log), "Nenhuma linha contém “zzz”.");
    }

    #[test]
    fn the_summary_has_the_time_and_the_exit_code_only_when_there_is_one() {
        let mut execution = run(ExecutionStatus::Failed, Some(t0()), Some(t0() + Duration::seconds(90)));
        assert_eq!(summary_parts(&execution, t0()), ["1 min 30 s"]);
        execution.exit_code = Some(3);
        assert_eq!(summary_parts(&execution, t0()), ["1 min 30 s", "Código de saída: 3"]);
        let queued = run(ExecutionStatus::Queued, None, None);
        assert_eq!(summary_parts(&queued, t0()), [t(Text::NoValue)]);
    }

    #[test]
    fn an_export_result_is_taken_only_for_its_own_execution() {
        let mine = ExecutionId::new();
        let other = ExecutionId::new();
        let saved = |id: &ExecutionId| NoticeKind::Exported {
            id: id.clone(),
            path: PathBuf::from("a.log"),
            bytes: 2_048,
        };
        assert_eq!(
            export_result(&saved(&mine), &mine),
            Some(ExportResult::Saved {
                path: PathBuf::from("a.log"),
                bytes: 2_048
            })
        );
        assert_eq!(export_result(&saved(&other), &mine), None);
    }

    #[test]
    fn an_export_failure_is_shown_and_other_errors_are_not() {
        let mine = ExecutionId::new();
        let failed = NoticeKind::Error {
            action: Action::ExportLog,
            failure: Failure::Other("disco cheio".into()),
        };
        assert_eq!(
            export_result(&failed, &mine),
            Some(ExportResult::Failed("disco cheio".into()))
        );
        let other_error = NoticeKind::Error {
            action: Action::QueryHistory,
            failure: Failure::Other("x".into()),
        };
        assert_eq!(export_result(&other_error, &mine), None);
    }

    #[test]
    fn other_notices_say_nothing_to_the_log_screen() {
        let mine = ExecutionId::new();
        assert_eq!(export_result(&NoticeKind::Done(Action::ExportLog), &mine), None);
        assert_eq!(export_result(&NoticeKind::Done(Action::Stop), &mine), None);
    }

    #[test]
    fn the_export_result_names_the_file_and_its_size() {
        let result = ExportResult::Saved {
            path: PathBuf::from("a.log"),
            bytes: 2_048,
        };
        assert_eq!(result_text(&result), "Exportado para a.log (2,0 KB)");
    }

    #[test]
    fn the_log_state_line_says_live_complete_failed_or_missing() {
        let id = ExecutionId::new();
        let mut state = open(&id);
        let log = state.log.as_mut().unwrap();
        assert_eq!(state_text(&log_state(log)), "acompanhando ao vivo");

        log.finished = true;
        assert_eq!(state_text(&log_state(log)), "log completo");

        log.failure = Some(Failure::NotConnected);
        assert_eq!(state_text(&log_state(log)), "Sem conexão com o serviço.");

        log.missing = true;
        assert_eq!(state_text(&log_state(log)), "Execução não encontrada.");
    }

    #[test]
    fn a_failure_message_is_the_daemons_own() {
        assert_eq!(failure_text(&Failure::Other("boom".into())), "boom");
    }

    #[test]
    fn the_details_show_a_dash_for_what_has_not_happened_yet() {
        let execution = run(ExecutionStatus::Queued, None, None);
        let rows = detail_rows(&execution, t0(), &Utc);
        let value = |key: Text| rows.iter().find(|(label, _)| *label == key).map(|(_, v)| v.clone());
        assert_eq!(value(Text::Started).as_deref(), Some("—"));
        assert_eq!(value(Text::Finished).as_deref(), Some("—"));
        assert_eq!(value(Text::Duration).as_deref(), Some("—"));
        assert_eq!(value(Text::ExitCode).as_deref(), Some("—"));
        assert_eq!(value(Text::ScheduledFor), None);
    }

    #[test]
    fn a_scheduled_run_shows_the_slot_it_was_for() {
        let mut execution = run(ExecutionStatus::Queued, None, None);
        execution.trigger = Trigger::Scheduled;
        execution.scheduled_for = Some(t0());
        let rows = detail_rows(&execution, t0(), &Utc);
        assert!(
            rows.iter()
                .any(|(label, value)| *label == Text::ScheduledFor && value == "12/11/2026 10:00:00")
        );
    }

    // ---- drawing ----

    fn draw(screen: &mut LogScreen, state: &mut AppState) {
        frame(|ui| {
            screen.show(ui, state);
        });
    }

    #[test]
    fn it_draws_without_an_open_execution() {
        let mut screen = LogScreen::default();
        let mut state = AppState::default();
        draw(&mut screen, &mut state);
    }

    #[test]
    fn it_draws_while_the_header_is_loading() {
        let id = ExecutionId::new();
        let mut screen = LogScreen::default();
        let mut state = open(&id);
        draw(&mut screen, &mut state);
    }

    #[test]
    fn it_draws_a_concluded_run_with_five_thousand_lines_without_trouble() {
        let id = ExecutionId::new();
        let mut screen = LogScreen::default();
        let mut state = open(&id);
        let mut execution = run(ExecutionStatus::Failed, Some(t0()), Some(t0() + Duration::seconds(90)));
        execution.id = id.clone();
        execution.exit_code = Some(3);
        execution.failure_reason = Some("código de saída 3".into());
        execution.log_bytes = 5 * 1024 * 1024;
        execution.log_truncated = true;
        set_header(&mut state, execution);
        let lines = (0..5_000)
            .map(|n| match n % 3 {
                0 => entry(LogKind::Stdout, &format!("linha {n}")),
                1 => entry(LogKind::Stderr, &format!("erro {n}")),
                _ => entry(LogKind::Meta, ""),
            })
            .collect();
        feed(&mut state, &id, lines);
        state.log.as_mut().unwrap().finished = true;
        draw(&mut screen, &mut state);
        assert_eq!(screen.rows.indices.len(), 5_000);
    }

    #[test]
    fn it_draws_a_run_in_progress_and_a_followed_log_that_failed() {
        let id = ExecutionId::new();
        let mut screen = LogScreen::default();
        let mut state = open(&id);
        set_header(&mut state, run(ExecutionStatus::Running, Some(t0()), None));
        feed(&mut state, &id, vec![entry(LogKind::Stdout, "em andamento")]);
        draw(&mut screen, &mut state);

        state.log.as_mut().unwrap().failure = Some(Failure::Other("o serviço fechou a conexão".into()));
        draw(&mut screen, &mut state);
    }

    #[test]
    fn it_draws_a_missing_execution_and_a_log_with_dropped_lines() {
        let id = ExecutionId::new();
        let mut screen = LogScreen::default();
        let mut state = open(&id);
        state.log.as_mut().unwrap().missing = true;
        draw(&mut screen, &mut state);

        let id = ExecutionId::new();
        state.go(Screen::Dashboard);
        state.go(Screen::Execution(id.clone()));
        feed(&mut state, &id, vec![entry(LogKind::Stdout, "resta uma")]);
        state.log.as_mut().unwrap().dropped = 12_345;
        draw(&mut screen, &mut state);
    }

    #[test]
    fn it_draws_when_the_filter_hides_every_line_and_when_lines_are_blank() {
        let id = ExecutionId::new();
        let mut screen = LogScreen::default();
        let mut state = open(&id);
        feed(
            &mut state,
            &id,
            vec![entry(LogKind::Stdout, ""), entry(LogKind::Stderr, "")],
        );
        let log = state.log.as_mut().unwrap();
        log.streams = StreamFilter {
            stdout: false,
            stderr: false,
            meta: false,
        };
        draw(&mut screen, &mut state);
        assert!(screen.rows.indices.is_empty());

        state.log.as_mut().unwrap().streams = StreamFilter::default();
        draw(&mut screen, &mut state);
        assert_eq!(screen.rows.indices.len(), 2);
    }

    #[test]
    fn it_draws_a_search_with_matches_without_any_and_a_blank_one() {
        let id = ExecutionId::new();
        let mut screen = LogScreen::default();
        let mut state = open(&id);
        set_header(&mut state, run(ExecutionStatus::Running, Some(t0()), None));
        feed(
            &mut state,
            &id,
            vec![
                entry(LogKind::Stdout, "Conectando ao servidor"),
                entry(LogKind::Stderr, "falha no SERVIDOR: servidor fora do ar"),
                entry(LogKind::Meta, "fim"),
            ],
        );
        for (query, rows) in [("servidor", 2), ("nada disso", 0), ("   ", 3), ("", 3)] {
            state.log.as_mut().unwrap().query = query.into();
            draw(&mut screen, &mut state);
            assert_eq!(screen.rows.indices.len(), rows, "query {query:?}");
        }
    }

    #[test]
    fn a_new_execution_starts_the_screens_own_state_again() {
        let first = ExecutionId::new();
        let mut screen = LogScreen::default();
        let mut state = open(&first);
        feed(&mut state, &first, vec![entry(LogKind::Stdout, "x")]);
        draw(&mut screen, &mut state);
        screen.follow = Follow::Paused { unseen: 4 };
        screen.jump = Some(Jump::Start);

        let second = ExecutionId::new();
        state.go(Screen::Dashboard);
        state.go(Screen::Execution(second));
        draw(&mut screen, &mut state);
        assert_eq!(screen.follow, Follow::Following);
        assert_eq!(screen.jump, None);
        assert!(
            state.log.as_ref().unwrap().query.is_empty(),
            "a new log starts without a search"
        );
    }

    /// A measurement, not a check: `cargo test -p win-scheduler-optimized-gui --release --lib -- --ignored --nocapture
    /// a_full_log`. It prints how long a full log (200 000 lines) takes to search and to draw.
    #[test]
    #[ignore = "a measurement; run it by hand, in release mode"]
    fn a_full_log_is_searched_and_drawn_in_a_frame_or_two() {
        let id = ExecutionId::new();
        let mut screen = LogScreen::default();
        let mut state = open(&id);
        set_header(&mut state, run(ExecutionStatus::Running, Some(t0()), None));
        let lines = (0..crate::state::MAX_LOG_ENTRIES)
            .map(|n| match n % 5 {
                0 => entry(
                    LogKind::Stderr,
                    &format!("Falha ao copiar o arquivo número {n} para o servidor"),
                ),
                _ => entry(
                    LogKind::Stdout,
                    &format!("copiando o arquivo número {n} de 200000 (ok)"),
                ),
            })
            .collect();
        feed(&mut state, &id, lines);
        let time = |what: &str, work: &mut dyn FnMut()| {
            let started = Instant::now();
            work();
            println!("{what}: {:?}", started.elapsed());
        };
        time("first frame, no search", &mut || draw(&mut screen, &mut state));
        time("frame, nothing changed", &mut || draw(&mut screen, &mut state));
        state.log.as_mut().unwrap().query = "servidor".into();
        time("frame, search typed (200 000 lines walked)", &mut || {
            draw(&mut screen, &mut state)
        });
        time("frame, search unchanged", &mut || draw(&mut screen, &mut state));
        feed(&mut state, &id, vec![entry(LogKind::Stdout, "servidor novo")]);
        time("frame, one line arrived, search on", &mut || {
            draw(&mut screen, &mut state)
        });
        let lines = (0..2_000)
            .map(|n| entry(LogKind::Stdout, &format!("mais {n} servidor")))
            .collect();
        feed(&mut state, &id, lines);
        time(
            "frame, 2 000 lines arrived at the cap (old ones leave), search on",
            &mut || draw(&mut screen, &mut state),
        );
        state.log.as_mut().unwrap().query = "nada disso".into();
        time("frame, search with no match", &mut || draw(&mut screen, &mut state));
    }

    #[test]
    fn an_export_result_appears_for_its_execution_and_goes_when_another_is_opened() {
        let id = ExecutionId::new();
        let mut screen = LogScreen::default();
        let mut state = open(&id);
        draw(&mut screen, &mut state);

        state.apply(
            Update::Exported {
                id: id.clone(),
                path: PathBuf::from("a.log"),
                bytes: 10,
            },
            Instant::now(),
        );
        draw(&mut screen, &mut state);
        assert_eq!(
            screen.result,
            Some(ExportResult::Saved {
                path: PathBuf::from("a.log"),
                bytes: 10
            })
        );

        let next = ExecutionId::new();
        state.go(Screen::Dashboard);
        state.go(Screen::Execution(next));
        draw(&mut screen, &mut state);
        assert_eq!(screen.result, None);
    }
}
