//! Undo / redo of the settings.

use crate::App;
use dither_core::Settings;
use eframe::egui;
use std::collections::VecDeque;

const MAX_STEPS: usize = 200;

pub struct History {
    undo: VecDeque<Settings>,
    redo: Vec<Settings>,
    /// The last recorded state.
    committed: Settings,
}

impl History {
    pub fn new(settings: &Settings) -> Self {
        Self {
            undo: VecDeque::new(),
            redo: Vec::new(),
            committed: settings.clone(),
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Take `settings` as the current state without recording a step.
    pub fn reset_to(&mut self, settings: &Settings) {
        self.committed = settings.clone();
    }

    fn record(&mut self, settings: &Settings) {
        if *settings != self.committed {
            self.undo
                .push_back(std::mem::replace(&mut self.committed, settings.clone()));
            if self.undo.len() > MAX_STEPS {
                self.undo.pop_front();
            }
            self.redo.clear();
        }
    }

    /// Swap `settings` with the previous state. Returns false if there is none.
    fn undo(&mut self, settings: &mut Settings) -> bool {
        let Some(prev) = self.undo.pop_back() else {
            return false;
        };
        self.redo.push(std::mem::replace(settings, prev));
        self.committed = settings.clone();
        true
    }

    fn redo(&mut self, settings: &mut Settings) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.undo.push_back(std::mem::replace(settings, next));
        self.committed = settings.clone();
        true
    }
}

impl App {
    /// Record a settings change once the user lets go (slider drags coalesce).
    pub fn commit_history(&mut self, ctx: &egui::Context) {
        // A thumbnail preview in the algorithm browser is not a change yet.
        if ctx.input(|i| i.pointer.any_down()) || self.algo.hover_restore.is_some() {
            return;
        }
        self.history.record(&self.settings);
    }

    pub fn undo(&mut self) {
        if self.history.undo(&mut self.settings) {
            self.after_history_step();
        }
    }

    pub fn redo(&mut self) {
        if self.history.redo(&mut self.settings) {
            self.after_history_step();
        }
    }

    fn after_history_step(&mut self) {
        self.selected_effect = None;
        self.request();
    }
}
