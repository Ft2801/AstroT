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

//! The question before Cosmic Clarity downloads its AI runtime and its models: what is
//! downloaded and how much it weighs on this system, known before anything starts.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

use astrot_engine::CosmicPlan;

use crate::app::{AstroTApp, Pending};
use crate::msgbox::{Answer, MessageBox, Topic};
use crate::session::LogLevel;
use crate::state::WindowKind;

/// The step of the user that waits, and the plan on its way.
pub(crate) struct CosmicAsk {
    step: Pending,
    plan: Option<Receiver<Option<CosmicPlan>>>,
    agreed: bool,
}

/// The words of a size in MB.
fn size_text(mb: u64) -> String {
    if mb >= 1000 { format!("{:.1} GB", mb as f64 / 1000.0) } else { format!("{mb} MB") }
}

/// The graphics support a build of PyTorch is made for.
fn backend_text(backend: &str) -> String {
    match backend {
        "directml" => "DirectML".into(),
        "xpu" => "Intel XPU".into(),
        "rocm" => "AMD ROCm".into(),
        "mps" => "Apple Metal".into(),
        "cpu" => "CPU".into(),
        cuda => {
            format!("NVIDIA CUDA {}", cuda.trim_start_matches("cu").split_at_checked(2).map_or(String::new(), |(a, b)| format!("{a}.{b}")))
        }
    }
}

/// The text of the question.
pub(crate) fn question(plan: Option<&CosmicPlan>) -> String {
    let t = crate::l10n::t;
    let mut lines = vec![t("Cosmic Clarity has to download what it runs on. This happens only once.").to_string(), String::new()];
    match plan {
        Some(p) => {
            if !p.backend.is_empty() {
                let name = backend_text(&p.backend);
                lines.push(if p.runtime_mb > 0 {
                    t("AI runtime (PyTorch for %1): about %2").replace("%1", &name).replace("%2", &size_text(p.runtime_mb))
                } else {
                    t("AI runtime (PyTorch for %1)").replace("%1", &name)
                });
            }
            if p.models_mb > 0 {
                lines.push(t("Cosmic Clarity models: about %1").replace("%1", &size_text(p.models_mb)));
            }
            if p.models_mb > 0 && p.runtime_mb > 0 {
                lines.push(t("Total: about %1").replace("%1", &size_text(p.runtime_mb + p.models_mb)));
            }
        }
        None => lines.push(t("The AI runtime (PyTorch) and the models: several GB.").to_string()),
    }
    lines.push(String::new());
    lines.push(t("The time it takes depends on the connection and on the computer. Do you want to continue?").to_string());
    lines.join("\n")
}

impl AstroTApp {
    /// Whether a step is held back because it would make Cosmic Clarity download something: the
    /// question comes first, and a yes runs the step.
    pub(crate) fn ask_before_cosmic_download(&mut self, step: &Pending) -> bool {
        if !self.background_jobs {
            return false;
        }
        let (uses, repair) = match step {
            Pending::ApplyTool(id) => {
                let tool = self.state.window(*id).map(|w| &w.kind);
                (matches!(tool, Some(WindowKind::Tool { command, .. }) if command == "cosmic_clarity"), false)
            }
            Pending::ExecLine(line) => {
                let mut words = line.split_whitespace();
                let command = words.next().unwrap_or_default().to_ascii_lowercase();
                (matches!(command.as_str(), "cosmic_clarity" | "cosmic_setup"), words.any(|w| w == "-repair"))
            }
            _ => return false,
        };
        if !uses || (!repair && astrot_engine::cosmic_ready()) {
            return false;
        }
        if let Some(ask) = &self.cosmic_ask {
            let agreed = ask.agreed && ask.step == *step;
            if agreed {
                self.cosmic_ask = None;
            }
            return !agreed;
        }
        // Without the bundled Python the command itself says what is missing.
        let Ok(cmd) = astrot_engine::cosmic_plan_command(&self.session.engine, repair) else { return false };
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(astrot_engine::cosmic_plan(cmd));
        });
        self.session.log(LogLevel::Info, "Checking what Cosmic Clarity has to download on this system...");
        self.cosmic_ask = Some(CosmicAsk { step: step.clone(), plan: Some(rx), agreed: false });
        true
    }

    /// Shows the question once the plan is known.
    pub(crate) fn poll_cosmic_plan(&mut self, ctx: &egui::Context) {
        if self.message_box.is_some() {
            return;
        }
        let Some(rx) = self.cosmic_ask.as_ref().and_then(|a| a.plan.as_ref()) else { return };
        let plan = match rx.try_recv() {
            Ok(plan) => plan,
            Err(TryRecvError::Disconnected) => None,
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                return;
            }
        };
        if let Some(ask) = &mut self.cosmic_ask {
            ask.plan = None;
        }
        self.message_box = Some(MessageBox {
            title: self.tr("Download Cosmic Clarity").to_string(),
            text: question(plan.as_ref()),
            buttons: vec![Answer::Yes, Answer::No],
            topic: Topic::CosmicDownload,
        });
    }

    pub(crate) fn cosmic_download_answered(&mut self, answer: Answer) {
        if answer != Answer::Yes {
            self.cosmic_ask = None;
            return;
        }
        if let Some(ask) = &mut self.cosmic_ask {
            ask.agreed = true;
            self.pending.push(ask.step.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_names_what_is_missing_and_its_weight() {
        let all = question(Some(&CosmicPlan { backend: "cu128".into(), runtime_mb: 2800, models_mb: 2810 }));
        for part in ["NVIDIA CUDA 12.8", "2.8 GB", "5.6 GB"] {
            assert!(all.contains(part), "{all}");
        }
        let runtime = question(Some(&CosmicPlan { backend: "directml".into(), runtime_mb: 250, models_mb: 0 }));
        assert!(runtime.contains("DirectML") && runtime.contains("250 MB") && !runtime.contains("GB"), "{runtime}");
    }
}
