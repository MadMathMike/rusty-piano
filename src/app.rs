use crate::bandcamp::Item;
use crate::collection::{Album, Collection};
use crate::download_manager::DownloadManager;
use crate::events::Event;
use crate::player::Player;

use anyhow::Result;
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Alignment, Constraint, Direction, Layout};
use ratatui::prelude::*;
use ratatui::text::Line;
use ratatui::widgets::{Tabs, Widget};
use rodio::OutputStream;
use std::sync::mpsc::{self, Sender, TryRecvError};
use tokio::runtime::Runtime;

#[derive(Clone)]
enum Tab {
    Bandcamp,
    Player,
}

pub struct App {
    pub exit: bool,
    tab: Tab,
    channel: (mpsc::Sender<Event>, mpsc::Receiver<Event>),
    collection: Collection,
    // TODO: should the collection just have the download manager? Probably...
    download_manager: DownloadManager,
    player: Player,
    error: String,
}

impl App {
    pub fn new(
        bandcamp_items: Vec<Item>,
        audio_output_stream: &OutputStream,
        download_runtime: Runtime,
    ) -> Self {
        let channel = mpsc::channel();
        let collection = Collection::from_bandcamp_items(bandcamp_items);
        let download_manager = DownloadManager::new(channel.0.clone(), download_runtime);
        let player = Player::new(audio_output_stream);

        App {
            exit: false,
            tab: Tab::Bandcamp,
            collection,
            download_manager,
            channel,
            player,
            error: "".to_owned(),
        }
    }

    pub fn clone_sender(&self) -> Sender<Event> {
        self.channel.0.clone()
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

        Line::from("rusty piano")
            .alignment(Alignment::Center)
            .render(header, buf);

        let [tabs, main] =
            Layout::vertical(vec![Constraint::Length(1), Constraint::Fill(1)]).areas(body);

        Tabs::new(["bandcamp", "player"])
            .highlight_style(Style::default().underlined())
            .select(self.tab.clone() as usize)
            .render(tabs, buf);

        match self.tab {
            Tab::Bandcamp => Widget::render(&mut self.collection, main, buf),
            Tab::Player => Widget::render(&mut self.player, main, buf),
        }

        Line::from(
                "'tab' switch tabs | '↑/↓' select album | '↵' download/play album | '␣' play/pause | '←/→' switch track | 'q' quit",
            )
            .alignment(Alignment::Center)
            .render(footer, buf);

        Line::from(self.error.clone()).render(error, buf);
    }

    pub fn handle_next_event(&mut self) -> Result<()> {
        match self.channel.1.try_recv() {
            Ok(event) => match event {
                Event::Input(key_event) => self.on_key_event(key_event)?,
                Event::AlbumDownloaded(id) => {
                    if let Some(album) = self.collection.set_downloaded(id) {
                        self.player.play_if_empty(album.into())?
                    }
                }
                Event::AlbumDownLoadFailed(id, err) => {
                    self.error = format!("{err:?}");
                    self.collection.set_failed(id);
                }
            },
            // TODO: consider letting the player have its own thread that tries to play the next track when appropriate
            // Or probably there should be a "track finished" event that gets sent to the channel
            Err(TryRecvError::Empty) => self.player.try_play_next_track()?,
            Err(_) => self.exit = true,
        }
        Ok(())
    }

    fn on_key_event(&mut self, key: KeyEvent) -> Result<()> {
        if key.kind != KeyEventKind::Press {
            return Ok(());
        }

        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            self.exit = true;
            return Ok(());
        }

        match key.code {
            KeyCode::Tab => {
                self.tab = match self.tab {
                    Tab::Bandcamp => Tab::Player,
                    Tab::Player => Tab::Bandcamp,
                }
            }
            KeyCode::Enter => {
                if let Some(album) = self
                    .collection
                    .download_selected_album(&self.download_manager)
                {
                    self.player.play(album.into())?
                }
            }
            KeyCode::Up => {
                self.collection.album_state.select_previous();
            }
            KeyCode::Down => {
                self.collection.album_state.select_next();
            }
            KeyCode::Left => {
                self.player.play_previous_track()?;
            }
            KeyCode::Right => {
                self.player.play_next_track()?;
            }
            KeyCode::Char(' ') => self.player.toggle_playback(),
            KeyCode::Char('d') => self.collection.download_all(&self.download_manager),
            KeyCode::Char('q') => self.exit = true,
            _ => (),
        };

        Ok(())
    }
}

impl From<&Album> for crate::player::Album {
    fn from(value: &Album) -> Self {
        Self {
            title: value.title.clone(),
            tracks: value
                .tracks
                .iter()
                .map(|track| crate::player::Track {
                    number: track.number.clone(),
                    title: track.title.clone(),
                    file_path: track.file_path.clone(),
                })
                .collect(),
            band_name: value.band_name.clone(),
        }
    }
}
