use std::path::PathBuf;

use crate::bandcamp::Bandcamp;
use crate::download_manager::DownloadManager;
use crate::events::Event;
use crate::player::Player;

use anyhow::Result;
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Alignment, Constraint, Direction, Layout};
use ratatui::prelude::*;
use ratatui::text::Line;
use ratatui::widgets::{Tabs, Widget};

#[derive(Clone)]
enum Tab {
    Bandcamp,
    Player,
}

pub struct App {
    pub exit: bool,
    tab: Tab,
    bandcamp: Bandcamp,
    download_manager: DownloadManager,
    player: Player,
    error: String,
}

impl App {
    // TODO: once other directories are in play (for music, for example), find a different way to construct
    // objects like App. Not scalable to just pass more data directories.
    pub fn new(download_manager: DownloadManager, player: Player, data_local_dir: PathBuf) -> Self {
        App {
            exit: false,
            tab: Tab::Bandcamp,
            bandcamp: Bandcamp::new(&data_local_dir),
            download_manager,
            player,
            error: "".to_owned(),
        }
    }

    pub fn tick(&mut self) -> Result<()> {
        self.player.tick()
    }

    pub fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let buf = frame.buffer_mut();
        let [header, body, footer, error] = Layout::default()
            .direction(Direction::Vertical)
            .margin(1)
            .constraints(vec![
                Constraint::Length(1),
                Constraint::Fill(1),
                Constraint::Length(1),
                Constraint::Length(1),
            ])
            .areas(area);

        Line::from(vec![
            Span::raw("'tab' switch tabs | "),
            Span::styled("rusty piano", Style::new().bold().underlined()),
            Span::raw(" | 'ctrl+c' exit"),
        ])
        .alignment(Alignment::Center)
        .render(header, buf);

        let [tabs, main] =
            Layout::vertical(vec![Constraint::Length(1), Constraint::Fill(1)]).areas(body);

        Tabs::new(["bandcamp", "player"])
            .highlight_style(Style::default().underlined())
            .select(self.tab.clone() as usize)
            .render(tabs, buf);

        let actions: Vec<&'static str>;

        match self.tab {
            Tab::Bandcamp => {
                actions = self.bandcamp.actions().collect();
                Widget::render(&mut self.bandcamp, main, buf);
            }
            Tab::Player => {
                actions = self.player.actions().collect();
                Widget::render(&mut self.player, main, buf);
            }
        }

        Line::from(actions.join(" | "))
            .alignment(Alignment::Center)
            .render(footer, buf);

        Line::from(self.error.clone()).render(error, buf);
    }

    pub fn handle_event(&mut self, event: Event) -> Result<()> {
        match event {
            Event::Input(key_event) => self.handle_key_event(key_event)?,
            Event::InputError(error) => return Err(error),
            Event::AlbumDownloaded(id) => {
                if let Some(album) = self.bandcamp.set_downloaded(id) {
                    self.player.play_if_empty(album)?;
                }
            }
            Event::AlbumDownLoadFailed(id, err) => {
                self.bandcamp.set_failed(id);
                self.error = format!("{err:?}");
            }
        }
        Ok(())
    }

    fn handle_key_event(&mut self, key: KeyEvent) -> Result<()> {
        if key.kind != KeyEventKind::Press {
            return Ok(());
        }

        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            self.exit = true;
            return Ok(());
        }

        match key.code {
            // TODO: should this work when the login modal is open?
            KeyCode::Tab => {
                self.tab = match self.tab {
                    Tab::Bandcamp => Tab::Player,
                    Tab::Player => Tab::Bandcamp,
                }
            }
            _ => {
                // TODO: For now, all key presses should get passed to the open tab,
                // but we'll change that later for certain global actions
                // e.g., KeyCode::Char(' ') => self.player.toggle_playback(),
                // e.g., KeyCode::Char('q') => self.exit = true,
                match self.tab {
                    Tab::Bandcamp => {
                        if let Some(action) = self.bandcamp.handle_key_event(key) {
                            match action {
                                crate::bandcamp::Action::Play(album) => self.player.play(album)?,
                                crate::bandcamp::Action::Download { album_id, tracks } => {
                                    self.download_manager.download(album_id, tracks)
                                }
                            }
                        }
                    }
                    Tab::Player => self.player.handle_key_event(key),
                }
            }
        };

        Ok(())
    }
}
