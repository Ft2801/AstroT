// -----------------------------------------------------------------------------
// This file is part of AstroT, a Professional Astrophotography Processing Suite.
// Copyright (C) 2026 Fabio Tempera (Ft2801)
//
// AstroT is free software: you can redistribute it and/or modify it under the
// terms of the GNU General Public License as published by the Free Software
// Foundation, either version 3 of the License, or (at your option) any later
// version.
//
// AstroT is distributed in the hope that it will be useful, but WITHOUT ANY
// WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR
// A PARTICULAR PURPOSE.  See the GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License along with
// AstroT.  If not, see <https://www.gnu.org/licenses/>.
//
// -----------------------------------------------------------------------------
// This file is an original work of AstroT.
// -----------------------------------------------------------------------------

//! The editable history: a step of the past opens its tool with the settings it had, on the image
//! as it was then. Apply runs it with the new ones and asks about the steps after it: made again,
//! made on a copy of the image, which keeps both versions, or removed. A step can also be taken
//! out. When a step cannot be made again nothing changes, and the steps of before
//! can be put back until the image changes again.

use std::collections::VecDeque;

use astrot_engine::{Outcome, ParamKind};
use serde_json::Value;

use crate::app::{AstroTApp, applied_steps, history_label};
use crate::l10n::t;
use crate::msgbox::{Answer, MessageBox, Topic};
use crate::session::{
    ApplyJob, Document, Hold, LogLevel, Replaced, Session, Shown, Snapshot, StepKind, history_bytes, history_full, image_bytes, trim_undo,
};
use crate::state::WindowKind;
use crate::states::State;

/// A step whose tool is open to change its settings: the image is at the state before it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct HistoryEdit {
    pub doc: u64,
    pub window: u64,
    /// The number of the step, from 1.
    pub step: usize,
    kind: StepKind,
    at: usize,
    later: usize,
}

#[derive(Debug)]
pub(crate) enum Again {
    Run { command: String, params: Value, kind: StepKind },
    Mask { state: State, label: String },
}

/// The steps being made again.
#[derive(Debug)]
pub(crate) struct Replay {
    doc: u64,
    edit: Option<HistoryEdit>,
    step: usize,
    queue: VecDeque<Again>,
    total: usize,
    /// The states of before, in the order of the redo list.
    old: Vec<Snapshot>,
    base: usize,
    started: std::time::Instant,
}

/// The command of a history line that holds its settings.
fn command_of(entry: &str) -> Option<(String, Value)> {
    let (command, params) = entry.split_once(' ')?;
    let params: Value = serde_json::from_str(params).ok()?;
    params.is_object().then(|| (command.to_string(), params))
}

/// The commands that move the pixels of the image.
const MOVE: [&str; 16] = [
    "autocrop",
    "binning",
    "binxy",
    "crop",
    "crop_rotate",
    "derotate",
    "eqcrop",
    "mirror",
    "mirrorx",
    "mirrorx_single",
    "mirrory",
    "resample",
    "resizecanvas",
    "rotate",
    "unwarp",
    "healpix",
];

/// Whether a step works on a place chosen on the image.
fn on_a_place(step: &Again) -> bool {
    match step {
        Again::Mask { state, .. } => state.look().masked,
        Again::Run { command, params, .. } => match command.as_str() {
            "background_neutralization" | "correction_brush" | "crop" | "crop_rotate" | "derotate" | "linear_defect" | "mask_shapes" => {
                true
            }
            "abe" => params.get("exclude").and_then(Value::as_array).is_some_and(|a| !a.is_empty()),
            _ => false,
        },
    }
}

/// The steps of `queue`, the first one numbered `number`, that work on a place of the image, when
/// `command` moves the pixels before them.
fn to_check<'a>(command: &str, queue: impl Iterator<Item = &'a Again>, number: usize) -> Vec<String> {
    if !MOVE.contains(&command) {
        return Vec::new();
    }
    let text = |(i, step): (usize, &Again)| {
        let name = match step {
            Again::Mask { label, .. } => history_label(label).0,
            Again::Run { command, .. } => t(&crate::dialogs::tool_title(command)).to_string(),
        };
        t("Step %1 (%2) works on a place chosen before this change: check that it is still the right one.")
            .replace("%1", &(number + i).to_string())
            .replace("%2", &name)
    };
    queue.enumerate().filter(|(_, step)| on_a_place(step)).map(text).collect()
}

/// The window that changes a step and the settings it takes: Align Channels writes its steps with
/// the names of its command.
fn window_of(command: &str, params: &Value, doc: u64) -> Option<(&'static str, Value)> {
    if command != "rgbalign" {
        return None;
    }
    let reference = params.get("reference").and_then(Value::as_u64).unwrap_or(1).to_string();
    let method = params.get("method").and_then(Value::as_str).unwrap_or("global");
    let mut values = serde_json::json!({ "align_mode": "channels", "rgb_view": doc, "rgb_method": method, "ref_channel": reference });
    if let Some(adjust) = params.get("adjust").filter(|v| !v.is_null()) {
        values["adjust"] = adjust.clone();
    }
    Some(("align_views", values))
}

/// Whether a step has a window with its settings.
fn has_window(s: &Session, command: &str, params: &Value) -> bool {
    match command {
        // the methods that need a selection belong to the console
        "rgbalign" => matches!(params.get("method").and_then(Value::as_str), None | Some("global" | "radial")),
        "rgbcomp" | "mask_shapes" | "batch_process" | "export_web" | "surface_mosaic" | "star_analysis" | "star_stats" => false,
        _ => s.engine.find(command).is_some_and(|spec| !spec.params.is_empty() && s.engine.dialog_defaults(spec.name).is_some()),
    }
}

/// Why the step `entry` cannot be made again, if it cannot.
fn refusal(s: &Session, entry: &str, kind: StepKind) -> Option<&'static str> {
    if kind == StepKind::Mask {
        return None;
    }
    match command_of(entry) {
        None => Some("it was made by hand or by a script"),
        Some((_, params)) if lost_copy(&params) => Some("the other image it used is no longer available"),
        Some((command, params)) => astrot_engine::batch_refusal(&s.engine, &command, &params),
    }
}

/// Whether the settings name the copy of an open image that went away with its session.
fn lost_copy(params: &Value) -> bool {
    match params {
        Value::String(s) => s.contains("astrot-views") && !std::path::Path::new(s).is_file(),
        Value::Array(all) => all.iter().any(lost_copy),
        Value::Object(all) => all.values().any(lost_copy),
        _ => false,
    }
}

/// Whether each step of the undo list has its own line in the history.
fn aligned(d: &Document, steps: &[String]) -> bool {
    d.undo.iter().zip(steps).all(|(s, e)| s.label == *e || e.split_once(' ').is_some_and(|(c, _)| c == s.label))
}

/// The steps after the first one of a redo list, in their order; `None` for one that has no
/// settings.
fn again(redo: &[Snapshot]) -> impl Iterator<Item = Option<Again>> + '_ {
    redo.iter().rev().skip(1).map(|s| match (s.kind, s.entry.as_deref().and_then(command_of)) {
        (StepKind::Mask, _) => Some(Again::Mask { state: s.state.clone(), label: s.label.clone() }),
        (kind, Some((command, params))) => Some(Again::Run { command, params, kind }),
        (_, None) => None,
    })
}

fn blocked_text(step: usize, entry: &str, why: &str) -> String {
    t("Step %1 (%2) cannot be made again: %3").replace("%1", &step.to_string()).replace("%2", &history_label(entry).0).replace("%3", t(why))
}

/// The lines of all the steps, the undone ones after the ones applied.
fn all_steps(d: &Document) -> Vec<String> {
    let undone = d.redo.iter().rev().map(|s| s.entry.clone().unwrap_or_else(|| s.label.clone()));
    applied_steps(d).into_iter().chain(undone).collect()
}

/// Why the step `step` (from 1) cannot be taken out: one after it cannot be made
/// again.
pub(crate) fn blocked(s: &Session, d: &Document, step: usize) -> Option<String> {
    let steps = all_steps(d);
    if !aligned(d, &steps) {
        return Some(t("The history of this image cannot be changed: a script has added states to it.").to_string());
    }
    steps
        .iter()
        .zip(d.undo.iter().chain(d.redo.iter().rev()))
        .enumerate()
        .skip(step)
        .find_map(|(i, (e, u))| refusal(s, e, u.kind).map(|why| blocked_text(i + 1, e, why)))
}

/// Why the settings of the step `step` cannot be changed.
pub(crate) fn uneditable(s: &Session, d: &Document, step: usize) -> Option<String> {
    let steps = all_steps(d);
    let settings = steps.get(step.checked_sub(1)?).and_then(|e| command_of(e));
    if !settings.is_some_and(|(command, params)| has_window(s, &command, &params)) {
        return Some(t("This step has no settings to change.").to_string());
    }
    (!aligned(d, &steps)).then(|| blocked(s, d, step).unwrap_or_default())
}

impl AstroTApp {
    fn steps(&mut self, doc: u64, n: usize, forward: bool) -> Result<(), String> {
        for _ in 0..n {
            if forward { self.session.redo(doc) } else { self.session.undo(doc) }.map_err(|e| e.to_string())?;
        }
        self.after_geometry_change(doc);
        Ok(())
    }

    fn free_for_history(&self) -> Result<(), String> {
        if self.engine_busy() || self.replay.is_some() {
            return Err(t("Wait for the end of the operation in progress.").to_string());
        }
        Ok(())
    }

    /// Brings the image to its last state: the steps undone before a change count as later ones.
    fn redo_all(&mut self, doc: u64) -> Result<(), String> {
        let undone = self.session.doc(doc).map_or(0, |d| d.redo.len());
        self.steps(doc, undone, true)
    }

    /// Opens the tool of the step `step` (from 1) with the settings it had, on the image before it.
    pub(crate) fn edit_step(&mut self, doc: u64, step: usize) -> Result<(), String> {
        self.free_for_history()?;
        self.leave_edit();
        let d = self.session.doc(doc).ok_or("the image is closed")?;
        if let Some(why) = uneditable(&self.session, d, step) {
            return Err(why);
        }
        self.redo_all(doc)?;
        let d = self.session.doc(doc).ok_or("the image is closed")?;
        let (command, params) = applied_steps(d).get(step - 1).and_then(|e| command_of(e)).ok_or("the step has no settings")?;
        let later = d.undo.len() + 1 - step;
        let (command, params) = window_of(&command, &params, doc).map_or((command, params), |(c, p)| (c.to_string(), p));
        let open = self.state.windows.iter().filter(|w| matches!(&w.kind, WindowKind::Tool { command: c, .. } if *c == command));
        for id in open.map(|w| w.id).collect::<Vec<_>>() {
            self.close_window(id);
        }
        if let Some(w) = self.state.image_window_of(doc) {
            self.state.activate(w);
        }
        self.steps(doc, later, false)?;
        // A tool that counts the used ones does not count this one.
        let opened = self.open_tool(&command);
        let window = opened.as_ref().ok().copied().filter(|id| {
            matches!(self.state.window(*id).map(|w| &w.kind), Some(WindowKind::Tool { command: c, target, .. }) if *c == command && *target == Some(doc))
        });
        let Some(window) = window else {
            self.steps(doc, later, true)?;
            return Err(opened.err().unwrap_or_else(|| t("This step has no settings to change.").to_string()));
        };
        let table = self.session.engine.find(&command).map(|s| s.params).unwrap_or_default();
        if let Some(WindowKind::Tool { values, .. }) = self.state.window_mut(window).map(|w| &mut w.kind)
            && let (Some(now), Value::Object(then)) = (values.as_object_mut(), params)
        {
            for (key, v) in then {
                let v = match (table.iter().find(|p| p.key == key).map(|p| &p.kind), v) {
                    // the other image is chosen again
                    (Some(ParamKind::View { .. }), _) => continue,
                    (Some(ParamKind::Text { multiline: true, .. }), Value::Array(lines)) if lines.iter().all(Value::is_string) => {
                        Value::String(lines.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n"))
                    }
                    (_, v) => v,
                };
                now.insert(key, v);
            }
        }
        if let Some(w) = self.state.window_mut(window) {
            w.title = t("%1 (step %2)").replace("%1", t(&w.title)).replace("%2", &step.to_string());
        }
        let d = self.session.doc(doc).ok_or("the image is closed")?;
        let kind = d.redo.last().map(|s| s.kind).unwrap_or_default();
        let at = d.current_step();
        self.history_edit = Some(HistoryEdit { doc, window, step, kind, at, later });
        if let Ok(d) = self.session.doc_mut(doc) {
            d.hold = Some(Hold { from: at, lost: Vec::new() });
        }
        self.session.log(
            LogLevel::Info,
            t("Step %1 is open: Apply changes it and asks about the steps after it, closing the window leaves everything as it was.")
                .replace("%1", &step.to_string()),
        );
        Ok(())
    }

    /// Whether the image is still where the edit left it.
    fn edit_holds(&self, e: HistoryEdit) -> bool {
        self.session.doc(e.doc).is_some_and(|d| d.current_step() == e.at && d.redo.len() == e.later)
    }

    /// Ends an edit without a change: the image goes back to its last state.
    fn leave_edit(&mut self) {
        let Some(e) = self.history_edit.take() else { return };
        if self.edit_holds(e)
            && let Err(why) = self.steps(e.doc, e.later, true)
        {
            self.session.log(LogLevel::Error, why);
        }
        let mut set_aside = false;
        if let Ok(d) = self.session.doc_mut(e.doc) {
            // another change of the image has taken the place of the later steps: they can come back
            let lost = d.hold.take().map(|h| h.lost).unwrap_or_default();
            if !lost.is_empty() && d.current_step() > e.at {
                let made = d.current_step() - e.at;
                d.replaced = Some(Replaced { steps: lost, made, revision: d.revision });
                set_aside = true;
            }
            trim_undo(d);
        }
        if set_aside {
            let text = t(
                "The image changed while step %1 was open, and the steps after it are gone: Undo the Change of the History puts them back.",
            );
            self.session.log(LogLevel::Warning, text.replace("%1", &e.step.to_string()));
            self.show_console_temporarily(4.0);
        }
        if self.state.window(e.window).is_some() {
            self.close_window(e.window);
        }
    }

    /// Every frame: an edit whose window was closed ends, and the steps of before go once the
    /// image has changed.
    pub(crate) fn pump_history(&mut self) {
        for d in &mut self.session.docs {
            if d.replaced.as_ref().is_some_and(|r| r.revision != d.revision) {
                d.replaced = None;
            }
        }
        self.tell_memory();
        let Some(e) = self.history_edit.filter(|_| self.replay.is_none()) else { return };
        if self.state.window(e.window).is_none() || !self.edit_holds(e) {
            self.leave_edit();
        }
    }

    /// The memory of the histories: each image knows what the others hold, and the console tells
    /// when states go to the disk, when the next step will take the oldest one away and when some
    /// have gone.
    fn tell_memory(&mut self) {
        let sizes: Vec<u64> = self.session.docs.iter().map(history_bytes).collect();
        let all: u64 = sizes.iter().sum();
        let (mut lines, mut notes) = (Vec::new(), Vec::new());
        for (d, own) in self.session.docs.iter_mut().zip(sizes) {
            d.elsewhere = all - own;
            if std::mem::take(&mut d.moved) > 0 && !d.told_moved {
                let text = t(
                    "%1: the history is larger than the memory it may take, and its older steps are now on the disk, in temporary files deleted when the image is closed. Undo reaches them as before.",
                );
                notes.push(text.replace("%1", &d.title));
                d.told_moved = true;
            }
            let gone = std::mem::take(&mut d.forgotten);
            if gone > 0 {
                let text = t(
                    "%1: neither the memory nor the disk has room for the history, and its oldest steps were removed (%2). Undo reaches the last %3.",
                );
                lines.push(text.replace("%1", &d.title).replace("%2", &gone.to_string()).replace("%3", &d.undo.len().to_string()));
                d.told_full = true;
            } else if !d.told_full && history_full(d) {
                let text = t(
                    "%1: the history holds %2 GB of memory and the disk has no room for it. The next step removes the oldest one: free some space on the disk, or save a copy of the image first if you may need to go back that far.",
                );
                lines.push(text.replace("%1", &d.title).replace("%2", &crate::space::gigabytes(own)));
                d.told_full = true;
            } else if d.told_full && !history_full(d) {
                d.told_full = false;
            }
        }
        for line in notes {
            self.session.log(LogLevel::Info, line);
        }
        for line in lines {
            self.session.log(LogLevel::Warning, line);
            self.show_console_temporarily(6.0);
        }
    }

    /// Why the steps of `d` cannot be made again for lack of memory, with `bytes` of old states.
    fn no_memory(bytes: u64, d: &Document) -> Option<String> {
        let (needed, free) = crate::states::short_of_memory(bytes, image_bytes(d))?;
        let text = t(
            "There is not enough free memory to run the steps again: %1 GB are needed and %2 GB are free. Close other images or programs and try again.",
        );
        Some(text.replace("%1", &crate::space::gigabytes(needed)).replace("%2", &crate::space::gigabytes(free)))
    }

    /// Apply of the window of a step: the step with its new settings, then the ones after it.
    /// `None` when the window edits no step.
    pub(crate) fn apply_edit(&mut self, window: u64, command: &str, values: &Value, background: bool) -> Option<Result<(), String>> {
        let e = self.history_edit.filter(|e| e.window == window)?;
        if !self.edit_holds(e) {
            return Some(Err(t("The image has changed: open the step from the history again.").to_string()));
        }
        let mut params = values.clone();
        if let Some(m) = params.as_object_mut() {
            m.remove("apply_to");
        }
        let first = Again::Run { command: command.to_string(), params, kind: e.kind };
        if e.later < 2 {
            return Some(self.start_replay(e.doc, e.step, Some(e), Some(first), true, background));
        }
        let later: Vec<Again> = self.session.doc(e.doc).map(|d| again(&d.redo).flatten().collect()).unwrap_or_default();
        self.ask_later_steps(e, command, &to_check(command, later.iter(), e.step + 1));
        self.history_ask = Some((e, first, background));
        Some(Ok(()))
    }

    /// Asks what happens to the steps after the one that has been changed.
    fn ask_later_steps(&mut self, e: HistoryEdit, command: &str, check: &[String]) {
        let why = self.session.doc(e.doc).and_then(|d| self.first_refused(d));
        let mut text = t("Step %1 (%2) has new settings. What should happen to the steps after it (%3)?")
            .replace("%1", &e.step.to_string())
            .replace("%2", t(&crate::dialogs::tool_title(command)))
            .replace("%3", &(e.later - 1).to_string());
        let mut buttons = vec![Answer::NewImage, Answer::RemoveSteps, Answer::Cancel];
        text += "\n\n";
        match &why {
            None => {
                buttons.insert(0, Answer::RepeatSteps);
                text += t("Repeat Them: they run again on this image, with the settings they had.");
                text += "\n";
                text += t("On a New Image: the change and the steps after it go on a copy, and this image stays as it is.");
            }
            Some((_, why)) => {
                text += why;
                text += "\n";
                text += t("On a New Image: the change goes on a copy with the steps up to that one, and this image stays as it is.");
            }
        }
        text += "\n";
        text += t("Remove Them: this image keeps the change only.");
        if !check.is_empty() {
            text += "\n\n";
            text += &check.join("\n");
        }
        let title = t("Steps after the Change").to_string();
        self.message_box = Some(MessageBox { title, text, buttons, topic: Topic::LaterSteps });
    }

    /// The first step to redo that cannot be made again: how many come before it, and why.
    fn first_refused(&self, d: &Document) -> Option<(usize, String)> {
        d.redo.iter().rev().enumerate().skip(1).find_map(|(i, s)| {
            let entry = s.entry.clone().unwrap_or_else(|| s.label.clone());
            refusal(&self.session, &entry, s.kind).map(|why| (i - 1, blocked_text(d.undo.len() + i + 1, &entry, why)))
        })
    }

    pub(crate) fn later_steps_answered(&mut self, answer: Answer) {
        let Some((e, first, background)) = self.history_ask.take() else { return };
        if answer == Answer::Cancel {
            return;
        }
        let short = self.session.doc(e.doc).filter(|_| answer != Answer::RemoveSteps);
        let short = short.and_then(|d| Self::no_memory(d.redo.iter().map(|s| s.state.bytes()).sum(), d));
        let done = if let Some(why) = short {
            Err(why)
        } else if !self.edit_holds(e) {
            Err(t("The image has changed: open the step from the history again.").to_string())
        } else if answer == Answer::NewImage {
            self.change_on_copy(e, first, background)
        } else {
            self.start_replay(e.doc, e.step, Some(e), Some(first), answer == Answer::RepeatSteps, background)
        };
        if let Err(why) = done {
            self.session.log(LogLevel::Error, why);
            self.show_console_temporarily(4.0);
        }
    }

    /// The changed step and the ones after it on a copy of the image before it; the image goes
    /// back to its last state.
    fn change_on_copy(&mut self, e: HistoryEdit, first: Again, background: bool) -> Result<(), String> {
        let d = self.session.doc(e.doc).ok_or("the image is closed")?;
        let run = self.first_refused(d).map_or(usize::MAX, |r| r.0);
        let queue = std::iter::once(first).chain(again(&d.redo).map_while(|s| s).take(run)).collect();
        let copy = self.copy_state(e.doc, d.current_step(), e.step)?;
        self.leave_edit();
        self.show_doc(copy);
        self.run_queue(copy, e.step, None, queue, Vec::new(), background)
    }

    /// A new image with the state `at` of another one, its mask included.
    fn copy_state(&mut self, doc: u64, at: usize, step: usize) -> Result<u64, String> {
        let d = self.session.doc(doc).ok_or("the image is closed")?;
        let (image, mask) = match d.state_at(Some(at)).ok_or_else(|| t("This state is no longer in memory.").to_string())? {
            Shown::Now(image) => (image.clone(), d.mask.clone()),
            Shown::Then(state) => {
                let frame = state.frame().ok_or_else(|| t("This step cannot be read back from the disk.").to_string())?;
                (frame.image.clone(), frame.mask.clone())
            }
        };
        let title = crate::mdi::child_title(&d.title, &format!("_step{step}"));
        let copy = self.session.add_image(title, image, None);
        self.session.doc_mut(copy).map_err(|e| e.to_string())?.mask = mask;
        Ok(copy)
    }

    /// The state `row` of the history (0 is the initial one) as an image of its own.
    pub(crate) fn copy_step(&mut self, doc: u64, row: usize) -> Result<(), String> {
        let dropped = self.session.doc(doc).ok_or("the image is closed")?.dropped;
        let copy = self.copy_state(doc, dropped + row, row)?;
        self.show_doc(copy);
        Ok(())
    }

    /// Takes the step `step` (from 1) out of the history.
    pub(crate) fn remove_step(&mut self, doc: u64, step: usize, background: bool) -> Result<(), String> {
        self.free_for_history()?;
        self.leave_edit();
        let d = self.session.doc(doc).ok_or("the image is closed")?;
        if let Some(why) = blocked(&self.session, d, step) {
            return Err(why);
        }
        let after = d.undo.iter().skip(step).chain(&d.redo);
        if let Some(why) = Self::no_memory(after.map(|s| s.state.bytes()).sum(), d) {
            return Err(why);
        }
        self.redo_all(doc)?;
        let d = self.session.doc(doc).ok_or("the image is closed")?;
        let later = (d.undo.len() + 1).checked_sub(step).filter(|_| step > 0).ok_or("there is no such step")?;
        self.steps(doc, later, false)?;
        self.start_replay(doc, step, None, None, true, background)
    }

    fn start_replay(
        &mut self,
        doc: u64,
        step: usize,
        edit: Option<HistoryEdit>,
        first: Option<Again>,
        repeat: bool,
        background: bool,
    ) -> Result<(), String> {
        let d = self.session.doc_mut(doc).map_err(|e| e.to_string())?;
        let mut queue: VecDeque<Again> = first.into_iter().collect();
        if repeat {
            match again(&d.redo).collect::<Option<Vec<_>>>() {
                Some(steps) => queue.extend(steps),
                None => return Err(t("The image has changed: open the step from the history again.").to_string()),
            }
        }
        let old = std::mem::take(&mut d.redo);
        // the step that changes, or the one that goes away
        let moved = match (edit, queue.front(), old.last().and_then(|s| s.entry.as_deref()).and_then(command_of)) {
            (Some(_), Some(Again::Run { command, .. }), _) => command.clone(),
            (None, _, Some((command, _))) => command,
            _ => String::new(),
        };
        let first = usize::from(edit.is_some());
        let check = to_check(&moved, queue.iter().skip(first), step + first);
        for text in check {
            self.session.log(LogLevel::Warning, text);
        }
        self.run_queue(doc, step, edit, queue, old, background)
    }

    fn run_queue(
        &mut self,
        doc: u64,
        step: usize,
        edit: Option<HistoryEdit>,
        queue: VecDeque<Again>,
        old: Vec<Snapshot>,
        background: bool,
    ) -> Result<(), String> {
        let d = self.session.doc_mut(doc).map_err(|e| e.to_string())?;
        let base = d.current_step();
        d.hold = Some(Hold { from: base, lost: Vec::new() });
        // the copy the previews work on is of the image before
        self.full_frame = None;
        crate::states::make_room(&old, image_bytes(d));
        let total = queue.len();
        self.replay = Some(Replay { doc, edit, step, queue, total, old, base, started: std::time::Instant::now() });
        self.replay_next(background)
    }

    /// Runs the next steps, here or one at a time on the worker thread.
    fn replay_next(&mut self, background: bool) -> Result<(), String> {
        loop {
            let Some(r) = self.replay.as_mut() else { return Ok(()) };
            let doc = r.doc;
            let number = r.step + r.total - r.queue.len();
            let last = r.step + r.total - 1;
            let done = match r.queue.pop_front() {
                None => {
                    self.replay_finished();
                    return Ok(());
                }
                Some(Again::Mask { state, label }) => {
                    let (w, h, _) = state.look().size;
                    let fits = self.session.doc(doc).is_some_and(|d| (d.image.width(), d.image.height()) == (w, h));
                    match state.frame().and_then(|f| f.mask.clone()) {
                        Some(m) if fits => self.session.attach_mask(doc, m, &label).map_err(|e| e.to_string()),
                        None if state.look().masked => Err(t("This step cannot be read back from the disk.").to_string()),
                        _ => Err(t("the mask no longer fits the image").to_string()),
                    }
                }
                Some(Again::Run { command, params, kind }) => {
                    let title = t("Step %1 of %2: %3")
                        .replace("%1", &number.to_string())
                        .replace("%2", &last.to_string())
                        .replace("%3", t(&crate::dialogs::tool_title(&command)));
                    let job = self.session.prepare_apply(doc, &command, &params).map(|j| j.into_step(kind));
                    match job {
                        Ok(job) if background => match self.spawn_step(job, command, title, params) {
                            Ok(()) => return Ok(()),
                            Err(e) => Err(e),
                        },
                        Ok(job) => {
                            let result = ApplyJob::run(&mut self.session.engine, &job);
                            self.step_result(job, result)
                        }
                        Err(e) => Err(e.to_string()),
                    }
                }
            };
            if let Err(e) = done {
                return Err(self.replay_failed(number, &e));
            }
        }
    }

    /// The outcome of a step in the document and in the console.
    pub(crate) fn step_result(&mut self, job: ApplyJob, result: astrot_core::Result<Outcome>) -> Result<(), String> {
        let out = self.session.finish_apply(job, result).map_err(|e| crate::dialogs::plain_error(&e.to_string()))?;
        for m in out.messages {
            self.session.log(LogLevel::Info, m);
        }
        Ok(())
    }

    /// The end of a step that ran on the worker thread.
    pub(crate) fn replay_done(&mut self, job: ApplyJob, result: astrot_core::Result<Outcome>) {
        let number = self.replay.as_ref().map_or(0, |r| r.step + r.total - r.queue.len() - 1);
        let next = match self.step_result(job, result) {
            Ok(()) => self.replay_next(true),
            Err(e) => Err(self.replay_failed(number, &e)),
        };
        if let Err(e) = next {
            self.session.log(LogLevel::Error, e);
            self.show_console_temporarily(4.0);
        }
    }

    /// The worker thread ended without a result.
    pub(crate) fn replay_lost(&mut self) {
        if let Some(number) = self.replay.as_ref().map(|r| r.step + r.total - r.queue.len() - 1) {
            let text = self.replay_failed(number, "The tool stopped without a result.");
            self.session.log(LogLevel::Error, text);
        }
    }

    /// Puts the steps of before back; the window of the step stays open for another try.
    fn replay_failed(&mut self, number: usize, why: &str) -> String {
        let Some(r) = self.replay.take() else { return why.to_string() };
        let made = self.session.doc(r.doc).map_or(0, |d| d.current_step().saturating_sub(r.base));
        self.put_back(r.doc, r.old, made);
        let open = r.edit.is_some_and(|e| self.state.window(e.window).is_some() && self.edit_holds(e));
        if !open {
            self.history_edit = None;
            if let Ok(d) = self.session.doc_mut(r.doc) {
                d.hold = None;
            }
            let later = self.session.doc(r.doc).map_or(0, |d| d.redo.len());
            if let Err(e) = self.steps(r.doc, later, true) {
                self.session.log(LogLevel::Error, e);
            }
        }
        t("Step %1 has not run: %2. The history is as it was before.")
            .replace("%1", &number.to_string())
            .replace("%2", crate::l10n::t_dyn(why).trim_end_matches('.'))
    }

    /// Goes back over the last `made` steps and makes `old` the steps to redo.
    fn put_back(&mut self, doc: u64, old: Vec<Snapshot>, made: usize) {
        for _ in 0..made {
            if self.session.undo(doc).is_err() {
                break;
            }
        }
        if let Ok(d) = self.session.doc_mut(doc) {
            d.redo = old;
        }
        self.after_geometry_change(doc);
    }

    fn replay_finished(&mut self) {
        let Some(r) = self.replay.take() else { return };
        let removed = r.edit.is_none() && !r.old.is_empty();
        self.history_edit = None;
        if let Some(e) = r.edit {
            self.close_window(e.window);
        }
        if let Ok(d) = self.session.doc_mut(r.doc) {
            d.hold = None;
            let made = d.current_step().saturating_sub(r.base);
            d.replaced = (!r.old.is_empty()).then(|| Replaced { steps: r.old, made, revision: d.revision });
            trim_undo(d);
            // without the state it started from the change cannot be undone
            if d.dropped > r.base {
                d.replaced = None;
            }
        }
        self.after_geometry_change(r.doc);
        let text = if removed { "Step %1 removed, steps run: %2 (%3 s)" } else { "Step %1 changed, steps run: %2 (%3 s)" };
        let text = t(text)
            .replace("%1", &r.step.to_string())
            .replace("%2", &r.total.to_string())
            .replace("%3", &format!("{:.1}", r.started.elapsed().as_secs_f64()));
        self.session.log(LogLevel::Success, text);
        self.show_console_temporarily(2.0);
    }

    /// Puts back the steps the last edit of the history has replaced.
    pub(crate) fn restore_steps(&mut self, doc: u64) -> Result<(), String> {
        self.free_for_history()?;
        let d = self.session.doc_mut(doc).map_err(|e| e.to_string())?;
        let now = d.revision;
        let Some(r) = d.replaced.take().filter(|r| r.revision == now) else {
            return Err(t("There is no change of the history to undo.").to_string());
        };
        self.put_back(doc, r.steps, r.made);
        let later = self.session.doc(doc).map_or(0, |d| d.redo.len());
        self.steps(doc, later, true)?;
        self.session.log(LogLevel::Success, t("The history is as it was before the change."));
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::app::Pending;

    fn app(lines: &[&str]) -> (AstroTApp, u64) {
        let mut app = AstroTApp::new().without_splash();
        let data: Vec<f32> = (0..32 * 24 * 3).map(|i| 0.05 + (i * 7919 % 500) as f32 / 1000.0).collect();
        let doc = app.session.add_image("edit.fit", astrot_core::Image::from_planar(32, 24, 3, data).unwrap(), None);
        app.show_doc(doc);
        lines.iter().for_each(|l| app.exec_console_line(l).unwrap());
        (app, doc)
    }

    fn pixels(app: &AstroTApp, doc: u64) -> Vec<f32> {
        app.session.doc(doc).unwrap().image.data().to_vec()
    }

    fn set(app: &mut AstroTApp, key: &str, v: Value) -> u64 {
        let id = app.history_edit.unwrap().window;
        let Some(WindowKind::Tool { values, .. }) = app.state.window_mut(id).map(|w| &mut w.kind) else { panic!("no tool") };
        assert!(values.get(key).is_some(), "{values}");
        values[key] = v;
        id
    }

    #[test]
    fn a_changed_step_gives_the_same_image_as_doing_it_all_again() {
        let (mut a, doc) = app(&["asinh 20", "mirrorx", "asinh 5"]);
        let before = pixels(&a, doc);
        a.run_one(Pending::EditStep { doc, step: 1 }).unwrap();
        assert_eq!((a.session.doc(doc).unwrap().undo.len(), a.session.doc(doc).unwrap().redo.len()), (0, 3), "the image before the step");
        let id = set(&mut a, "beta", serde_json::json!(60.0));
        a.apply_tool(id).unwrap();
        assert_eq!(a.message_box.take().unwrap().buttons, [Answer::RepeatSteps, Answer::NewImage, Answer::RemoveSteps, Answer::Cancel]);
        a.later_steps_answered(Answer::RepeatSteps);
        let (b, other) = app(&["asinh 60", "mirrorx", "asinh 5"]);
        assert_eq!(pixels(&a, doc), pixels(&b, other));
        assert_eq!(applied_steps(a.session.doc(doc).unwrap()), applied_steps(b.session.doc(other).unwrap()));
        assert!(a.history_edit.is_none() && a.state.window(id).is_none());
        // the steps of before, then nothing left to put back
        a.run_one(Pending::RestoreSteps { doc }).unwrap();
        assert_eq!(pixels(&a, doc), before);
        assert_eq!(applied_steps(a.session.doc(doc).unwrap()).len(), 3);
        assert!(a.run_one(Pending::RestoreSteps { doc }).is_err());
    }

    #[test]
    fn a_window_closed_or_a_step_that_fails_leaves_the_history_as_it_was() {
        let (mut a, doc) = app(&["asinh 20", "mirrorx", "asinh 5"]);
        let before = pixels(&a, doc);
        a.run_one(Pending::EditStep { doc, step: 1 }).unwrap();
        let id = a.history_edit.unwrap().window;
        a.close_window(id);
        a.pump_history();
        assert!(a.history_edit.is_none() && pixels(&a, doc) == before);
        assert_eq!(a.session.doc(doc).unwrap().undo.len(), 3);
        // a line the engine refuses, in the middle of the steps to make again
        let d = a.session.doc_mut(doc).unwrap();
        let n = d.history.len();
        d.history[n - 1] = r#"asinh {"beta":"no"}"#.into();
        a.run_one(Pending::EditStep { doc, step: 1 }).unwrap();
        let id = set(&mut a, "beta", serde_json::json!(60.0));
        a.apply_tool(id).unwrap();
        a.later_steps_answered(Answer::Cancel);
        assert!(a.history_edit.is_some());
        a.apply_tool(id).unwrap();
        a.later_steps_answered(Answer::RepeatSteps);
        assert!(a.session.log.iter().any(|l| l.level == LogLevel::Error));
        assert!(a.history_edit.is_some(), "the window stays for another try");
        a.close_window(id);
        a.pump_history();
        assert_eq!(pixels(&a, doc), before);
    }

    #[test]
    fn the_steps_after_a_change_go_on_a_copy_or_away() {
        let (mut a, doc) = app(&["asinh 20", "mirrorx", "asinh 5"]);
        let before = pixels(&a, doc);
        let open = |a: &mut AstroTApp| {
            a.run_one(Pending::EditStep { doc, step: 1 }).unwrap();
            let id = set(a, "beta", serde_json::json!(60.0));
            a.apply_tool(id).unwrap();
        };
        open(&mut a);
        a.later_steps_answered(Answer::NewImage);
        let copy = a.session.docs.last().unwrap().id;
        let (b, other) = app(&["asinh 60", "mirrorx", "asinh 5"]);
        assert_eq!(pixels(&a, copy), pixels(&b, other));
        assert_eq!(a.session.doc(copy).unwrap().undo.len(), 3);
        assert_eq!((pixels(&a, doc), a.session.doc(doc).unwrap().undo.len()), (before.clone(), 3), "the image keeps its history");
        open(&mut a);
        a.later_steps_answered(Answer::RemoveSteps);
        let (b, other) = app(&["asinh 60"]);
        assert_eq!((pixels(&a, doc), a.session.doc(doc).unwrap().undo.len()), (pixels(&b, other), 1));
        a.restore_steps(doc).unwrap();
        assert_eq!(pixels(&a, doc), before);
        // a step in the middle that only a hand can make: a copy goes as far as it
        a.session.set_buffer(doc, 32, 24, 3, vec![0.5; 32 * 24 * 3]).unwrap();
        open(&mut a);
        assert_eq!(a.message_box.take().unwrap().buttons, [Answer::NewImage, Answer::RemoveSteps, Answer::Cancel]);
        a.later_steps_answered(Answer::NewImage);
        assert_eq!(a.session.docs.last().unwrap().undo.len(), 3);
        assert_eq!(a.session.doc(doc).unwrap().undo.len(), 4);
        // a state of the past as an image of its own
        a.copy_step(doc, 2).unwrap();
        let (b, other) = app(&["asinh 20", "mirrorx"]);
        assert_eq!(pixels(&a, a.session.docs.last().unwrap().id), pixels(&b, other));
    }

    #[test]
    fn a_step_chosen_in_the_list_is_changed_with_the_ones_after_it() {
        // a click on a step brings the image there, with the later steps undone
        let (mut a, doc) = app(&["asinh 20", "mirrorx", "asinh 5"]);
        a.run_one(Pending::JumpHistory { doc, steps: 2 }).unwrap();
        let d = a.session.doc(doc).unwrap();
        assert!(uneditable(&a.session, d, 1).is_none() && blocked(&a.session, d, 1).is_none());
        a.run_one(Pending::EditStep { doc, step: 1 }).unwrap();
        let id = set(&mut a, "beta", serde_json::json!(60.0));
        a.apply_tool(id).unwrap();
        a.later_steps_answered(Answer::RepeatSteps);
        let (b, other) = app(&["asinh 60", "mirrorx", "asinh 5"]);
        assert_eq!(pixels(&a, doc), pixels(&b, other));
        a.run_one(Pending::JumpHistory { doc, steps: 1 }).unwrap();
        a.run_one(Pending::RemoveStep { doc, step: 2 }).unwrap();
        let (b, other) = app(&["asinh 60", "asinh 5"]);
        assert_eq!(pixels(&a, doc), pixels(&b, other));
        assert_eq!(a.session.doc(doc).unwrap().undo.len(), 2);
    }

    #[test]
    fn a_step_is_taken_out_and_masks_follow() {
        let (mut a, doc) = app(&["mirrorx"]);
        let mask: astrot_core::Samples = (0..32 * 24).map(|i| f32::from(u8::from(i % 32 < 16))).collect();
        a.session.attach_mask(doc, mask.clone(), "Mask").unwrap();
        let words = |a: &AstroTApp| a.session.engine.parse_words("asinh", &["30".to_string()]).unwrap().1;
        a.session.apply(doc, "asinh", &words(&a)).unwrap();
        a.remove_step(doc, 1, false).unwrap();
        let (mut b, other) = app(&[]);
        b.session.attach_mask(other, mask.clone(), "Mask").unwrap();
        b.session.apply(other, "asinh", &words(&b)).unwrap();
        assert_eq!(pixels(&a, doc), pixels(&b, other), "the mask limits the step again");
        assert_eq!(a.session.doc(doc).unwrap().mask.as_ref(), Some(&mask));
        // a step made by hand blocks the ones before it, not itself
        a.session.set_buffer(doc, 32, 24, 3, vec![0.5; 32 * 24 * 3]).unwrap();
        let d = a.session.doc(doc).unwrap();
        assert!(blocked(&a.session, d, 1).unwrap().contains('3') && blocked(&a.session, d, 3).is_none());
    }

    /// The image a change of the first of `lines` into `with` gives, beside the one of doing it all.
    fn changed(lines: &[&str], key: &str, v: Value, with: &[&str]) -> (AstroTApp, u64) {
        let (mut a, doc) = app(lines);
        a.run_one(Pending::EditStep { doc, step: 1 }).unwrap();
        let id = set(&mut a, key, v);
        a.apply_tool(id).unwrap();
        a.later_steps_answered(Answer::RepeatSteps);
        let (b, other) = app(with);
        assert_eq!(pixels(&a, doc), pixels(&b, other), "{:?}", a.session.log.last());
        (a, doc)
    }

    #[test]
    fn steps_on_a_place_are_named_when_the_pixels_move() {
        let told = |a: &AstroTApp| a.session.log.iter().filter(|l| l.level == LogLevel::Warning && l.text.contains("place chosen")).count();
        let (a, doc) =
            changed(&["binxy 2", "crop 1 1 8 6", "asinh 5"], "factor", serde_json::json!(3), &["binxy 3", "crop 1 1 8 6", "asinh 5"]);
        assert_eq!(told(&a), 1);
        assert_eq!(a.session.doc(doc).unwrap().image.width(), 8);
        let (a, _) = changed(&["asinh 20", "crop 1 1 8 6"], "beta", serde_json::json!(60.0), &["asinh 60", "crop 1 1 8 6"]);
        assert_eq!(told(&a), 0);
        // a step taken out, and a crop that no longer fits
        let (mut a, doc) = app(&["binxy 2", "crop 1 1 8 6"]);
        a.remove_step(doc, 1, false).unwrap();
        assert_eq!(told(&a), 1);
        let (mut a, doc) = app(&["binxy 2", "crop 6 6 10 6"]);
        let before = pixels(&a, doc);
        a.run_one(Pending::EditStep { doc, step: 1 }).unwrap();
        let id = set(&mut a, "factor", serde_json::json!(4));
        a.apply_tool(id).unwrap();
        a.later_steps_answered(Answer::RepeatSteps);
        a.close_window(id);
        a.pump_history();
        assert_eq!((pixels(&a, doc), a.session.doc(doc).unwrap().undo.len()), (before, 2));
        assert!(a.session.doc(doc).unwrap().hold.is_none());
    }

    #[test]
    fn a_change_from_elsewhere_during_an_edit_loses_nothing() {
        let (mut a, doc) = app(&["asinh 20", "mirrorx", "asinh 5"]);
        let before = pixels(&a, doc);
        a.run_one(Pending::EditStep { doc, step: 1 }).unwrap();
        a.exec_console_line("asinh 40").unwrap();
        a.exec_console_line("neg").unwrap();
        a.pump_history();
        assert!(a.history_edit.is_none() && a.session.doc(doc).unwrap().undo.len() == 2);
        a.restore_steps(doc).unwrap();
        assert_eq!((pixels(&a, doc), a.session.doc(doc).unwrap().undo.len()), (before, 3));
    }

    /// Steps in any order, with masks, crops and turns: one taken out gives the image made without
    /// it, or changes nothing when a later one no longer fits, and the steps always come back.
    #[test]
    fn any_step_taken_out_of_any_history_can_come_back() {
        const LINES: [&str; 11] = [
            "asinh 8",
            "mirrorx",
            "mirrory",
            "crop 1 1 12 9",
            "gauss 1",
            "rmgreen",
            "neg",
            "binxy 2",
            "mask_from_lum",
            "resample 2",
            "crop 20 16 30 20",
        ];
        let mut seed = 7usize;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) % (1 << 31);
            (seed >> 8) % n
        };
        let (mut made, mut refused) = (0, 0);
        for round in 0..60 {
            let mut lines = Vec::new();
            for _ in 0..2 + next(5) {
                lines.push(LINES[next(LINES.len())]);
            }
            // the crop of an enlarged image, outside of it when the enlargement goes
            if round == 0 {
                lines = vec!["resample 2", "crop 20 16 30 20", "asinh 8"];
            }
            let mut a = AstroTApp::new().without_splash();
            let data: Vec<f32> = (0..32 * 24 * 3).map(|i| 0.05 + (i * 7919 % 500) as f32 / 1000.0).collect();
            let doc = a.session.add_image("any.fit", astrot_core::Image::from_planar(32, 24, 3, data).unwrap(), None);
            a.show_doc(doc);
            // a crop may not fit after two others: the history is the lines that ran
            lines.retain(|l| a.exec_console_line(l).is_ok());
            let look = |a: &AstroTApp| {
                let d = a.session.doc(doc).unwrap();
                (d.image.data().to_vec(), d.mask.clone(), applied_steps(d), d.redo.len())
            };
            let before = look(&a);
            if before.2.len() != lines.len() || lines.is_empty() {
                continue;
            }
            let step = if round == 0 { 1 } else { 1 + next(lines.len()) };
            let case = format!("round {round}: {lines:?} without {step}");
            if a.remove_step(doc, step, false).is_err() {
                refused += 1;
                assert!(look(&a) == before, "{case}: a refusal changes nothing");
                continue;
            }
            made += 1;
            let kept: Vec<&str> = lines.iter().enumerate().filter(|(i, _)| i + 1 != step).map(|(_, l)| *l).collect();
            let (b, other) = app(&kept);
            assert_eq!(pixels(&a, doc), pixels(&b, other), "{case}");
            // up and down the new history, then the old one again
            let new = look(&a);
            let n = a.session.doc(doc).unwrap().undo.len();
            a.steps(doc, n, false).unwrap();
            a.steps(doc, n, true).unwrap();
            assert!(look(&a) == new, "{case}: undo and redo");
            if a.restore_steps(doc).is_ok() {
                assert!(look(&a) == before, "{case}: the steps of before");
            }
        }
        assert!(made > 20 && refused > 0, "{made} {refused}");
    }

    #[test]
    fn a_saved_project_keeps_an_editable_history() {
        let dir = std::env::temp_dir().join(format!("astrot_history_project_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (mut a, doc) = app(&["asinh 20", "crop 2 2 20 16", "asinh 5"]);
        let mask: astrot_core::Samples = (0..20 * 16).map(|i| f32::from(u8::from(i % 20 < 9))).collect();
        a.session.attach_mask(doc, mask, "Mask").unwrap();
        let words = a.session.engine.parse_words("asinh", &["30".to_string()]).unwrap().1;
        a.session.apply(doc, "asinh", &words).unwrap();
        let edit = |a: &mut AstroTApp, doc: u64| {
            a.run_one(Pending::EditStep { doc, step: 1 }).unwrap();
            let id = set(a, "beta", serde_json::json!(60.0));
            a.apply_tool(id).unwrap();
            a.later_steps_answered(Answer::RepeatSteps);
            pixels(a, doc)
        };
        let file = dir.join("p.astrotproj");
        a.session.engine.cwd.clone_from(&dir);
        a.session.engine.prefs.insert("paths/project_root".into(), dir.join("root").display().to_string());
        a.project_write(&file, None);
        let mut b = AstroTApp::new().without_splash();
        b.session.engine.cwd.clone_from(&dir);
        b.session.engine.prefs.insert("paths/project_root".into(), dir.join("root").display().to_string());
        b.project_load(&file, None, false);
        let other = b.session.docs.first().expect("the image of the project").id;
        assert_eq!(b.session.doc(other).unwrap().undo.len(), 5);
        assert_eq!(edit(&mut a, doc), edit(&mut b, other));
        b.restore_steps(other).unwrap();
        a.restore_steps(doc).unwrap();
        assert_eq!(pixels(&a, doc), pixels(&b, other));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_step_whose_other_image_went_away_is_told() {
        let copy = astrot_core::scratch::views().join("history-lost.fit");
        std::fs::write(&copy, b"x").unwrap();
        let params = serde_json::json!({ "refs": [copy.to_string_lossy()], "beta": 3 });
        assert!(!lost_copy(&params));
        std::fs::remove_file(&copy).unwrap();
        assert!(lost_copy(&params));
        assert!(!lost_copy(&serde_json::json!({ "file": "/data/gone.fit" })));
        let s = Session::new();
        let why = refusal(&s, &format!("pm {params}"), StepKind::default());
        assert_eq!(why, Some("the other image it used is no longer available"));
    }

    #[test]
    fn the_state_an_edit_started_from_is_never_dropped() {
        let (mut a, doc) = app(&["neg", "neg"]);
        let d = a.session.doc_mut(doc).unwrap();
        d.hold = Some(Hold { from: 1, lost: Vec::new() });
        for _ in 0..80 {
            let s = d.undo[0].clone();
            d.undo.push(s);
            trim_undo(d);
        }
        assert_eq!((d.dropped, d.undo.len()), (1, 81));
        d.hold = None;
        trim_undo(d);
        assert!(d.dropped > 1);
    }

    /// Every step that offers its settings opens the window that has them.
    #[test]
    fn every_step_that_can_be_changed_has_its_window() {
        let mut wrong = Vec::new();
        for channels in [1usize, 3] {
            let mut a = AstroTApp::new().without_splash();
            let data: Vec<f32> = (0..64 * 48 * channels).map(|i| 0.05 + (i * 7919 % 500) as f32 / 1000.0).collect();
            let doc = a.session.add_image("all.fit", astrot_core::Image::from_planar(64, 48, channels, data).unwrap(), None);
            a.show_doc(doc);
            let names: Vec<&str> = a.session.engine.commands().iter().filter(|c| c.needs_image).map(|c| c.name).collect();
            for name in names {
                if crate::dialogs::required_channels(name).is_some_and(|c| c != channels) || !has_window(&a.session, name, &Value::Null) {
                    continue;
                }
                a.session.apply(doc, "neg", &serde_json::json!({})).unwrap();
                let values = a.session.engine.dialog_defaults(name).unwrap_or_else(|| serde_json::json!({}));
                let n = {
                    let d = a.session.doc_mut(doc).unwrap();
                    let last = d.history.len() - 1;
                    d.history[last] = format!("{name} {values}");
                    d.undo.last_mut().unwrap().label = name.into();
                    d.undo.len()
                };
                if let Err(e) = a.edit_step(doc, n) {
                    wrong.push(format!("{name} on {channels}: {e}"));
                }
                a.leave_edit();
                a.session.undo(doc).unwrap();
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
