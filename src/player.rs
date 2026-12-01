use anyhow::Result;
use crossterm::event::KeyCode;
use ratatui::prelude::*;
use ratatui::widgets::{Block, List, ListState, StatefulWidget, Widget};
use rodio::{Decoder, OutputStream, OutputStreamBuilder, Sink};
use std::{fs::File, path::PathBuf};

pub struct Player {
    // Even though we don't use this, it must live as long as the Player
    // to keep sound playing.
    _output_stream: OutputStream,
    sink: Sink,
    album: Option<Album>,
    tracks_state: ListState,
}

impl Player {
    pub fn new() -> Result<Self> {
        let _output_stream = OutputStreamBuilder::open_default_stream()?;
        let sink = Sink::connect_new(_output_stream.mixer());

        Ok(Self {
            _output_stream,
            sink,
            album: None,
            tracks_state: ListState::default(),
        })
    }

    pub fn play(&mut self, album: Album) -> Result<()> {
        self.sink.stop();
        self.tracks_state = ListState::default();
        self.album = Some(album);
        self.play_track(0)
    }

    pub fn play_if_empty(&mut self, album: Album) -> Result<()> {
        if self.sink.empty() {
            self.play(album)
        } else {
            Ok(())
        }
    }

    pub fn toggle_playback(&self) {
        match self.sink.is_paused() {
            true => self.sink.play(),
            false => self.sink.pause(),
        }
    }

    fn play_previous_track(&mut self) -> Result<()> {
        if self.album.is_some() {
            let current_index = self.tracks_state.selected();
            let previous_index = current_index.filter(|i| *i > 0).map_or(0, |i| i - 1);

            self.play_track(previous_index)
        } else {
            Ok(())
        }
    }

    fn play_next_track(&mut self) -> Result<()> {
        if self.album.is_some() {
            let current_index = self.tracks_state.selected();
            let track_index = current_index.map_or(0, |i| i + 1);

            self.play_track(track_index)
        } else {
            Ok(())
        }
    }

    pub fn tick(&mut self) -> Result<()> {
        // Should play the next track iff a track is not currently loaded.
        // A paused track is still considered loaded
        if self.sink.empty() {
            // Note: We do not automatically unload the album. As a user, when the
            // music suddenly stops I have this default behaviour where I check to
            // see if the music ended because the long song just finished. Being
            // able to look at the player to see that the last song is the one that
            // just played helps confirm my suspicion, and I can then go look for
            // another album to play.
            self.play_next_track()?
        }

        Ok(())
    }

    fn play_track(&mut self, track_index: usize) -> Result<()> {
        if let Some(track) = self.album.as_ref().unwrap().tracks.get(track_index) {
            self.sink.stop();
            let file = File::open(&track.file_path)?;
            let source = Decoder::try_from(file)?;
            self.sink.append(source);
            self.sink.play();

            self.tracks_state.select(Some(track_index));
        }

        Ok(())
    }

    pub fn actions(&self) -> impl Iterator<Item = &'static str> + use<> {
        let has_album = self.album.is_some();

        std::iter::empty()
            .chain(has_album.then_some("'␣' play/pause"))
            .chain(has_album.then_some("'←/→' prev/next"))
    }

    // TODO: return result instead of silently failing. This is one place
    // where we would detect a file that we couldn't open/decode for playback.
    pub fn handle_key_event(&mut self, key: crossterm::event::KeyEvent) {
        match key.code {
            KeyCode::Left => {
                self.play_previous_track();
            }
            KeyCode::Right => {
                self.play_next_track();
            }
            KeyCode::Char(' ') => {
                self.toggle_playback();
            }
            _ => {}
        }
    }
}

pub struct Album {
    pub title: String,
    pub band_name: String,
    pub tracks: Vec<Track>,
}

pub struct Track {
    pub number: u8,
    pub title: String,
    pub file_path: PathBuf,
}

impl Widget for &mut Player {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        let tracks: Vec<String> = self.album.as_ref().map_or(Vec::new(), |album| {
            album
                .tracks
                .iter()
                .map(|track| format!("{:02} - {}", track.number, track.title))
                .collect()
        });

        let title = self
            .album
            .as_ref()
            .map_or(format!(""), |a| format!("{} by {}", a.title, a.band_name));

        let list = List::new(tracks)
            .highlight_symbol("▶️")
            .block(Block::bordered().title(title));

        StatefulWidget::render(list, area, buf, &mut self.tracks_state);
    }
}
