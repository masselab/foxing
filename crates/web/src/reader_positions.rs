use crate::reader_limits::ReaderClient;
use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, MutexGuard, PoisonError};
use uuid::Uuid;

pub const READER_POSITION_CAPACITY: usize = 8192;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ReaderView {
    pub holder: ReaderClient,
    pub file_id: Uuid,
    pub view_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReaderNavigation {
    pub view: ReaderView,
    pub turn: u64,
}

struct ReaderPlace {
    turn: u64,
    page: usize,
}

#[derive(Default)]
struct PositionTable {
    pages: HashMap<ReaderView, ReaderPlace>,
    arrivals: VecDeque<ReaderView>,
}

pub struct ReaderPositions {
    capacity: usize,
    table: Mutex<PositionTable>,
}

impl ReaderPositions {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            table: Mutex::new(PositionTable::default()),
        }
    }

    fn table(&self) -> MutexGuard<'_, PositionTable> {
        self.table.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn record(&self, navigation: ReaderNavigation, page: usize) {
        let ReaderNavigation { view, turn } = navigation;
        let mut table = self.table();
        if let Some(known) = table.pages.get_mut(&view) {
            if turn >= known.turn {
                *known = ReaderPlace { turn, page };
            }
            return;
        }
        table.arrivals.push_back(view.clone());
        table.pages.insert(view, ReaderPlace { turn, page });
        while table.arrivals.len() > self.capacity {
            if let Some(oldest) = table.arrivals.pop_front() {
                table.pages.remove(&oldest);
            }
        }
    }

    pub fn current(&self, view: &ReaderView) -> Option<usize> {
        self.table().pages.get(view).map(|place| place.page)
    }

    pub fn remove_file(&self, file_id: Uuid) {
        let mut table = self.table();
        table.pages.retain(|view, _| view.file_id != file_id);
        table.arrivals.retain(|view| view.file_id != file_id);
    }

    pub fn len(&self) -> usize {
        self.table().pages.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Default for ReaderPositions {
    fn default() -> Self {
        Self::new(READER_POSITION_CAPACITY)
    }
}
