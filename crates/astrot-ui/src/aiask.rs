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

//! The question before the AI components are downloaded, on the packages that leave them out. A no
//! loses nothing: the question comes back with the next tool that needs them, and the download
//! stays in the menu, in the Settings and in the command `ai_runtime get`.

use astrot_engine::AiComponents;

use crate::app::{AstroTApp, Pending};
use crate::msgbox::{Answer, MessageBox, Topic};
use crate::session::LogLevel;
use crate::state::WindowKind;

/// What the portable package that holds the components weighs, in MB.
const PACKAGE_MB: u32 = 350;

/// The step of the user that waits for the components.
pub(crate) struct AiAsk {
    step: Option<Pending>,
    /// The components on this computer are of another version, and still run.
    outdated: bool,
    /// The user agreed: whether the download was seen at work, and the frames without it.
    running: Option<(bool, u32)>,
}

/// What the question and the log say of the download after a no.
const LATER: &str = "Download them now? You can also do it later: AstroT asks again when a tool needs them, and the download is always in Process > AI Processing > Download AI Components and in the Settings.";
const REFUSED: &str = "The AI components were not downloaded. You find the download in Process > AI Processing > Download AI Components.";

/// The text of the question.
fn question(outdated: bool) -> String {
    let t = crate::l10n::t;
    let first = if outdated {
        "This version of AstroT uses newer AI components than the ones on this computer."
    } else {
        "Cosmic Clarity, GraXpert, StarNet++, the Aberration Remover and the Python scripts run on AI components that are not on this computer yet."
    };
    [
        t(first).to_string(),
        t("They are downloaded only once: about %1 MB.").replace("%1", &PACKAGE_MB.to_string()),
        String::new(),
        t(LATER).to_string(),
    ]
    .join("\n")
}

/// The commands of the lines of a script.
fn commands(text: &str) -> Vec<String> {
    text.lines().filter_map(|l| l.split_whitespace().next()).map(str::to_ascii_lowercase).collect()
}

impl AstroTApp {
    /// The commands a step runs, as far as they are known before it starts.
    fn commands_of(&self, step: &Pending) -> Vec<String> {
        match step {
            Pending::ApplyTool(id) => match self.state.window(*id).map(|w| &w.kind) {
                Some(WindowKind::Tool { command, .. }) => vec![command.clone()],
                _ => Vec::new(),
            },
            Pending::ExecLine(line) => commands(line),
            Pending::RunScriptFile(path) => commands(&std::fs::read_to_string(path).unwrap_or_default()),
            _ => Vec::new(),
        }
    }

    /// Whether a step is held back because it needs the AI components: the question comes first,
    /// and the step runs once they are in place.
    pub(crate) fn ask_before_ai_download(&mut self, step: &Pending) -> bool {
        if !self.background_jobs {
            return false;
        }
        let commands = self.commands_of(step);
        if !commands.iter().any(|c| astrot_engine::uses_ai_components(&self.session.engine, c)) {
            return false;
        }
        let outdated = match astrot_engine::ai_components(&self.session.engine) {
            AiComponents::Included | AiComponents::Installed(_) => return false,
            AiComponents::Outdated(_) if self.ai_later => return false,
            AiComponents::Outdated(_) => true,
            AiComponents::Missing => false,
        };
        if self.ai_ask.is_none() {
            self.ask_ai_components(Some(step.clone()), outdated);
        }
        true
    }

    /// Download AI Components of the menu and of the Settings: the question when there is something
    /// to download, else the check of what is there.
    pub(crate) fn download_ai_components(&mut self) {
        match astrot_engine::ai_components(&self.session.engine) {
            AiComponents::Included | AiComponents::Installed(_) => self.pending.push(Pending::ExecLine("ai_runtime get".into())),
            AiComponents::Outdated(_) => self.ask_ai_components(None, true),
            AiComponents::Missing => self.ask_ai_components(None, false),
        }
    }

    fn ask_ai_components(&mut self, step: Option<Pending>, outdated: bool) {
        // a download at work, or another question, is not replaced
        if self.ai_ask.is_some() || self.message_box.is_some() {
            return;
        }
        self.ai_ask = Some(AiAsk { step, outdated, running: None });
        self.message_box = Some(MessageBox {
            title: self.tr("Download AI Components").to_string(),
            text: question(outdated),
            buttons: vec![Answer::Yes, Answer::No],
            topic: Topic::AiDownload,
        });
    }

    pub(crate) fn ai_download_answered(&mut self, answer: Answer) {
        if answer == Answer::Yes {
            if let Some(ask) = &mut self.ai_ask {
                ask.running = Some((false, 0));
                self.pending.push(Pending::ExecLine("ai_runtime get".into()));
            }
            return;
        }
        let Some(ask) = self.ai_ask.take() else { return };
        if ask.outdated {
            // the ones in place still run: not asked again before the next start
            self.ai_later = true;
            self.pending.extend(ask.step);
        } else {
            let text = self.tr(REFUSED);
            let text = text.to_string();
            self.session.log(LogLevel::Info, text);
        }
    }

    /// Runs the step that waited once the components are in place, and forgets it when they are not.
    pub(crate) fn poll_ai_download(&mut self, ctx: &egui::Context) {
        let busy = self.engine_busy() || !self.pending.is_empty();
        let Some((seen, idle)) = self.ai_ask.as_mut().and_then(|a| a.running.as_mut()) else { return };
        if busy {
            *seen = true;
            return;
        }
        *idle += 1;
        if !*seen && *idle < 30 {
            ctx.request_repaint();
            return;
        }
        let Some(ask) = self.ai_ask.take() else { return };
        if matches!(astrot_engine::ai_components(&self.session.engine), AiComponents::Included | AiComponents::Installed(_)) {
            self.pending.extend(ask.step);
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_says_where_the_download_is_after_a_no() {
        for outdated in [false, true] {
            let text = question(outdated);
            assert!(text.contains("350") && !text.contains("%1"), "{text}");
        }
        // the way to the entry is the one the menu shows, in every language
        use crate::l10n::{Lang, tr};
        for lang in [Lang::En, Lang::It, Lang::Es, Lang::Fr, Lang::De] {
            let way = ["Process", "AI Processing", "Download AI Components"].map(|l| tr(lang, l)).join(" > ");
            for text in [LATER, REFUSED] {
                assert!(tr(lang, text).contains(&way), "{way}: {}", tr(lang, text));
            }
        }
    }

    #[test]
    fn a_no_drops_the_step_and_leaves_the_question_for_the_next_time() {
        let mut app = AstroTApp::default();
        app.ask_ai_components(Some(Pending::ExecLine("rar".into())), false);
        assert!(app.message_box.take().is_some());
        app.ai_download_answered(Answer::No);
        assert!(app.ai_ask.is_none() && app.pending.is_empty() && !app.ai_later);
        app.ask_ai_components(Some(Pending::ExecLine("rar".into())), false);
        assert!(app.message_box.take().is_some(), "asked again");
        app.ai_download_answered(Answer::Yes);
        assert_eq!(app.pending, vec![Pending::ExecLine("ai_runtime get".into())]);
    }

    #[test]
    fn a_no_to_an_update_runs_the_step_with_the_components_in_place() {
        let mut app = AstroTApp::default();
        let step = Pending::ExecLine("rar".into());
        app.ask_ai_components(Some(step.clone()), true);
        app.ai_download_answered(Answer::No);
        assert!(app.ai_later);
        assert_eq!(app.pending, vec![step]);
    }

    #[test]
    fn the_commands_of_a_script_are_the_first_words_of_its_lines() {
        assert_eq!(commands("# a\n\nGraXpert -op=bge\n  save x"), vec!["#", "graxpert", "save"]);
    }
}
