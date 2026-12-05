use anyhow::Result;
use crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Position};
use ratatui::widgets::{Block, List, ListState, StatefulWidget, Widget};
use std::fs::File;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use crate::auth::OAuthToken;
use crate::bandcamp::{self, api::*};
use crate::events::Event::{self, AuthSuccessful};
use crate::json_l::read_lines_buf;
use crate::login_modal::{self, LoginModal};
use crate::player::Album;
use crate::secrets;
use crate::spinner::Spinner;

impl AsRef<str> for OAuthToken {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

#[derive(PartialEq, Clone)]
enum DownloadState {
    NotDownloaded,
    Downloading,
    Downloaded,
    DownloadFailed,
}

pub enum Action {
    Play(Album),
    Download {
        album_id: u32,
        tracks: Vec<(String, PathBuf)>,
    },
}

struct ItemViewModel {
    item: Item,
    download_state: DownloadState,
}

enum AuthState {
    LoggedOut,
    LoggingIn,
    Authenticated(BandcampClient),
}

impl AuthState {
    fn is_logged_out(&self) -> bool {
        matches!(self, AuthState::LoggedOut)
    }

    fn is_logging_in(&self) -> bool {
        matches!(self, AuthState::LoggingIn)
    }

    fn is_logged_in(&self) -> bool {
        matches!(self, AuthState::Authenticated(_))
    }

    fn client(&self) -> Option<BandcampClient> {
        match self {
            AuthState::Authenticated(c) => Some(c.clone()),
            _ => None,
        }
    }
}

pub struct Bandcamp {
    auth_state: AuthState,
    collection: Vec<ItemViewModel>,
    album_state: ListState,
    login_modal: Option<LoginModal>,
    mpsc_tx: Sender<Event>,
    spinner: Option<Spinner>,
}

impl Bandcamp {
    pub fn new(data_local_dir: PathBuf, mpsc_tx: Sender<Event>) -> Self {
        // TODO: retain this collection path for writing to the collection later
        let mut collection_path = data_local_dir;
        collection_path.push("collection.jsonl");

        let collection: Vec<ItemViewModel> = match File::open(&collection_path) {
            Ok(file) => read_lines_buf::<Item>(file)
                // TODO: address unwrap here.
                // If the file is corrupted, users won't know how to fix the issue.
                // The collection refresh mechanism (not yet built) might help with that,
                // but we should at least log the error.
                // Also, app launch will fail if the file is corrupted. `main` could
                // load the collection and pass the collection in (as was done previously),
                // but I'm not sure I want that responsbility in `main`. I kind of want the
                // knowledge about that file's contents to stay within the bandcamp module.
                .unwrap()
                .into_iter()
                .map(|item| {
                    let track_paths = item
                        .tracks
                        .iter()
                        .map(|track| to_file_path(&item, &track))
                        .collect::<Vec<PathBuf>>();

                    let download_state = if track_paths.iter().all(|t| t.exists()) {
                        DownloadState::Downloaded
                    } else {
                        DownloadState::NotDownloaded
                    };

                    ItemViewModel {
                        item,
                        download_state,
                    }
                })
                .collect(),
            Err(_) => vec![],
        };

        let mut album_state = ListState::default();

        if collection.len() > 0 {
            album_state.select(Some(0));
        }

        Bandcamp {
            auth_state: AuthState::LoggedOut,
            collection,
            album_state,
            login_modal: None,
            mpsc_tx,
            spinner: None,
        }
    }

    pub fn actions(&self) -> Vec<&'static str> {
        let mut actions = Vec::with_capacity(4);

        if self.login_modal.is_some() {
            if !self.auth_state.is_logged_in() {
                // TODO: move these to the login_modal
                actions.push("'esc' close");
                actions.push("'⇥' next");
                actions.push("'⇤' prev");
                actions.push("'↵' submit");
            }
        } else {
            if self.auth_state.is_logged_out() {
                actions.push("'l' login");
            } else if self.auth_state.is_logged_in() {
                actions.push("'r' refresh");
            }

            if !self.collection.is_empty() {
                actions.push("'↑/↓' select album");
                actions.push("'↵' play album");
            }
        }

        actions
    }

    pub fn handle_key_event(&mut self, key: crossterm::event::KeyEvent) -> Option<Action> {
        if self.auth_state.is_logging_in() {
            // If we're processing an auth request, we probably ignore
            // key presses (until we think of something better to do)
            return None;
        }

        if let Some(login_modal) = &mut self.login_modal {
            if let Some(command) = login_modal.handle_key_event(key) {
                match command {
                    login_modal::Action::Close => {
                        self.login_modal = None;
                    }
                    login_modal::Action::Submit(credentials) => {
                        self.auth_state = AuthState::LoggingIn;

                        let mpsc_tx = self.mpsc_tx.clone();

                        thread::spawn(move || {
                            let bandcamp_client_result = bandcamp::api::login(credentials);

                            match bandcamp_client_result {
                                Ok(OAuthResponse {
                                    access_token,
                                    refresh_token,
                                }) => {
                                    let event: crate::events::Event = AuthSuccessful {
                                        access_token: access_token.into(),
                                        refresh_token: refresh_token.into(),
                                    };

                                    let _ = mpsc_tx.send(event);
                                }
                                Err(_) => {} // TODO: report failures
                            }
                        });
                    }
                }
            }

            return None;
        }

        match key.code {
            KeyCode::Up => self.album_state.select_previous(),
            KeyCode::Down => self.album_state.select_next(),
            KeyCode::Enter => {
                if let Some(selected) = self.album_state.selected() {
                    let item_view_model = self.collection.get_mut(selected).unwrap();
                    let item = &item_view_model.item;

                    match item_view_model.download_state {
                        DownloadState::NotDownloaded => {
                            item_view_model.download_state = DownloadState::Downloading;
                            return Some(Action::Download {
                                album_id: item.tralbum_id,
                                tracks: item
                                    .tracks
                                    .iter()
                                    .map(|track| {
                                        (track.hq_audio_url.clone(), to_file_path(item, track))
                                    })
                                    .collect(),
                            });
                        }
                        DownloadState::Downloading => {}
                        DownloadState::Downloaded => {
                            return Some(Action::Play((&item_view_model.item).into()));
                        }
                        DownloadState::DownloadFailed => todo!("Prompt login refresh"),
                    }
                }
            }
            KeyCode::Char('r') => {
                todo!("re-acquire collection");

                // kick off thread to write the collection to a tmp file
                //   publish event that collection is written
                // catch event that it was written
                //   re-parse the collection file and
            }
            KeyCode::Char('d') => todo!("download all that aren't downloaded"),
            KeyCode::Char('l') => {
                // TODO: do we need to disable this option if we're properly authenticated?
                // If not, should we still display the option in the actions at the bottom?
                self.login_modal = Some(LoginModal::new());

                if let Ok(refresh_token) = secrets::retrieve("bandcamp_refresh_token") {
                    self.auth_state = AuthState::LoggingIn;

                    self.spinner = Some(Spinner::new(10));

                    let mpsc_tx = self.mpsc_tx.clone();

                    thread::spawn(move || {
                        // TODO: remove this when done testing spinner
                        thread::sleep(Duration::from_secs(5));

                        let bandcamp_client_result = bandcamp::api::refresh(refresh_token);

                        match bandcamp_client_result {
                            Ok(OAuthResponse {
                                access_token,
                                refresh_token,
                            }) => {
                                let event: crate::events::Event = AuthSuccessful {
                                    access_token: access_token.into(),
                                    refresh_token: refresh_token.into(),
                                };

                                let _ = mpsc_tx.send(event);
                            }
                            Err(_) => {} // TODO: report failures
                        }
                    });
                }
            }
            _ => {}
        }

        None
    }

    pub fn set_failed(&mut self, id: u32) {
        if let Some(item_view_model) = self
            .collection
            .iter_mut()
            .find(|item_view_model| item_view_model.item.tralbum_id == id)
        {
            item_view_model.download_state = DownloadState::DownloadFailed;
        }
    }

    pub fn set_downloaded(&mut self, id: u32) -> Option<Album> {
        if let Some(item_view_model) = self
            .collection
            .iter_mut()
            .find(|item_view_model| item_view_model.item.tralbum_id == id)
        {
            item_view_model.download_state = DownloadState::Downloaded;
            Some((&(item_view_model.item)).into())
        } else {
            None
        }
    }

    pub fn captures_input(&self) -> bool {
        self.login_modal.is_some()
    }

    pub fn tick(&mut self) {
        if let Some(spinner) = &mut self.spinner {
            spinner.tick();
        }
    }

    // TODO: explore an alternative rendering paradigm where cursor_position
    // doesn't have to be passed up
    pub fn cursor_position(&self) -> Option<Position> {
        self.login_modal
            .as_ref()
            .and_then(|login_modal| login_modal.cursor_position())
    }

    pub fn init_client(
        &mut self,
        access_token: OAuthToken,
        refresh_token: OAuthToken,
    ) -> Result<()> {
        secrets::store("bandcamp_refresh_token", &refresh_token.0)?;

        let client = BandcampClient::from_tokens(access_token.0, refresh_token.0)?;
        self.auth_state = AuthState::Authenticated(client);

        self.login_modal = None;
        self.spinner = None;

        Ok(())
    }
}

impl From<&Item> for Album {
    fn from(value: &Item) -> Self {
        Self {
            title: value.title.clone(),
            tracks: value
                .tracks
                .iter()
                .map(|track| crate::player::Track {
                    number: track.track_number,
                    title: track.title.clone(),
                    file_path: to_file_path(&value, &track),
                })
                .collect(),
            band_name: value.band_info.name.clone(),
        }
    }
}

fn to_file_path(album: &Item, track: &Track) -> PathBuf {
    // This is incomplete, but works for now as it address the one album in my library with a problem:
    // The album "tempor / jester" by A Unicorn Masquerade resulted in a jester subdirectory
    fn filename_safe_char(char: char) -> bool {
        char != '/'
    }

    let mut band_name = album.band_info.name.clone();
    band_name.retain(filename_safe_char);
    let mut album_title = album.title.clone();
    album_title.retain(filename_safe_char);
    // TODO: download path should partially built with a safe, absolute, and (hopefully) configurable path.
    let mut path = PathBuf::from(format!("./bandcamp/{band_name}/{album_title}"));

    let mut track_title = track.title.clone();
    track_title.retain(filename_safe_char);
    path.push(format!("{:02} - {track_title}.mp3", track.track_number));
    path
}

// TODO: remove this once collection refresh mechanism is built
// fn cache_collection(
//     client: &BandcampClient,
//     collection_path: &Path,
//     page_size: usize,
// ) -> Result<Vec<Item>> {
//     print!("Caching collection... ");
//     std::io::stdout().flush()?;
//     let items = client.get_collection(page_size)?;
//     println!("Done!");

//     let file = File::create(&collection_path)?;
//     write_lines_buf(file, items.iter())?;

//     Ok(items)
// }

impl Widget for &mut Bandcamp {
    fn render(self, area: ratatui::prelude::Rect, buf: &mut ratatui::prelude::Buffer) {
        let album_titles = self
            .collection
            .iter()
            .map(|item_view_models| {
                let icon = match item_view_models.download_state {
                    DownloadState::NotDownloaded => '💾',
                    DownloadState::Downloading => '⏳',
                    DownloadState::Downloaded => '✅',
                    DownloadState::DownloadFailed => '🚨',
                };
                format!("{} {icon}", item_view_models.item.title.clone())
            })
            .collect::<Vec<String>>();

        let list = List::new(album_titles)
            .block(Block::bordered())
            .highlight_symbol(">");

        StatefulWidget::render(list, area, buf, &mut self.album_state);

        if let Some(login_modal) = &mut self.login_modal {
            login_modal.render(
                area.centered(
                    Constraint::Length(LoginModal::SIZE.width),
                    Constraint::Length(LoginModal::SIZE.height),
                ),
                buf,
            );
        }

        if let Some(spinner) = &self.spinner {
            spinner.render(
                area.centered(Constraint::Length(12), Constraint::Length(3)),
                buf,
            );
        }
    }
}
