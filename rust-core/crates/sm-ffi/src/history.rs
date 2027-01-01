use super::*;

// Board history only covers Document. Capture the owning session in the same transaction.
#[derive(Default)]
pub(super) struct History {
    pub(super) undo: VecDeque<Checkpoint>,
    pub(super) redo: VecDeque<Checkpoint>,
    pub(super) pending: Option<Checkpoint>,
}

impl History {
    pub(super) fn push(&mut self, value: Checkpoint) {
        if self.undo.len() >= 64 {
            self.undo.pop_front();
        }
        self.undo.push_back(value);
        self.redo.clear();
        // Charge each shared drawing once. Undo and redo only move these snapshots.
        let mut seen = std::collections::HashSet::new();
        let mut bytes = 0;
        for i in (0..self.undo.len()).rev() {
            for drawing in self.undo[i].ink.values() {
                if seen.insert(drawing.as_ptr()) { bytes += drawing.len(); }
            }
            if bytes > 8 * LIMIT {
                self.undo.drain(..=i);
                break;
            }
        }
    }
}

macro_rules! session_history {
    ($($name:ident : $ty:ty),* $(,)?) => {
        pub(super) struct Checkpoint { document: Arc<Document>, $($name: $ty),* }

        impl Session {
            pub(super) fn checkpoint(&self) -> Checkpoint {
                Checkpoint { document: self.board.snapshot(), $($name: self.$name.clone()),* }
            }

            pub(super) fn restore_history(&mut self, redo: bool) -> bool {
                if self.board.is_busy() { return false; }
                let old = self.checkpoint();
                let (from,to) = if redo {
                    (&mut self.history.redo,&mut self.history.undo)
                } else {
                    (&mut self.history.undo,&mut self.history.redo)
                };
                let Some(next) = from.back() else { return false };
                if self.board.replace_snapshot(next.document.clone()).is_err() { return false; }
                let next = from.pop_back().unwrap();
                $(self.$name = next.$name;)*
                to.push_back(old);
                self.history.pending = None;
                self.selected = None;
                self.highlight.clear();
                self.trail.clear();
                self.draft = None;
                self.table_overlay = None;
                self.rev += 1;
                true
            }
        }
    };
}

session_history! {
    geometry: Option<J>, layers: BTreeMap<String,String>, draw_layer: String,
    construction_vis: String, director_enabled: bool, director_mode: String,
    only_this_beat: bool, director_auto_dimming: bool, director_beat: usize,
    director_beats: Arc<Vec<DirectorBeat>>, exact_labels: bool, dual_view: bool,
    dual_view_curve: usize, deriv_order: usize, continuity_tracking: bool,
    pinned_formulas: Vec<PinnedFormula>, director_dirty: bool, ink: BTreeMap<String,Arc<str>>,
}
