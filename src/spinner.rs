use ratatui::prelude::*;
use ratatui::widgets::{Block, Clear, Widget};
use std::time::{Duration, Instant};

const POSITION_UPDATE_INTERVAL: Duration = Duration::from_millis(100);

pub struct Spinner {
    length: u16,
    position: u16,
    instant: Instant,
}

impl Spinner {
    pub fn new(length: u16) -> Self {
        Self {
            length,
            position: 0,
            instant: Instant::now(),
        }
    }

    // TODO: Consider an alternative where position is computed from the
    // elapsed time instead of tracking and updating a position. Proposed by
    // Claude.
    pub fn tick(&mut self) {
        if self.instant.elapsed() < POSITION_UPDATE_INTERVAL {
            // Not enough time has passed, so we don't want to adjust the position yet.
            return;
        }

        self.instant = Instant::now();

        self.position = self.position.wrapping_add(1);
    }
}

impl Widget for &Spinner {
    fn render(self, area: Rect, buf: &mut Buffer) {
        Clear.render(area, buf);
        let block = Block::bordered();
        // Capture inner area before giving away the block to render
        let inner = block.inner(area);
        block.render(area, buf);

        // TODO: what to do about this scenario? How do TUIs handle app sizing concerns broadly?
        if inner.is_empty() {
            return;
        }

        let width = inner.width;
        // Our progress bar can't take up the whole width, else it won't be visible
        let length = self.length.min(width - 1);
        let start = self.position % width;

        // Since clear above sets blank spaces at all positions within the area,
        // we only need to add the characters for the progress bar
        for offset in 0..length {
            let x = inner.x + (start + offset) % width;
            buf[(x, inner.y)].set_char('>');
        }
    }
}
