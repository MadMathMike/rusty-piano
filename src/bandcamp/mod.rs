use anyhow::Result;
use crossterm::event::KeyCode;
use ratatui::widgets::{Block, List, ListState, StatefulWidget, Widget};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::path::PathBuf;
use std::str::FromStr;

use crate::json_l::read_lines_buf;
use crate::player::Album;

mod auth;

pub struct RefreshToken(String);

impl AsRef<str> for RefreshToken {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

pub struct BandcampClient {
    client: Client,
    access_token: String,
    refresh_token: String,
}

// TODO: the init methods, from_credentials and from_refresh_token, ought to be async operations
// Figure out how to adjust app architecture to support that
impl BandcampClient {
    pub fn refresh_token(&self) -> &str {
        &self.refresh_token
    }

    pub fn from_credentials(username: &str, password: &str) -> Result<(Self, RefreshToken)> {
        let (client, tokens) = auth::from_credentials(username, password)?;

        Ok((
            Self {
                client,
                access_token: tokens.access_token,
                refresh_token: tokens.refresh_token.clone(),
            },
            RefreshToken(tokens.refresh_token),
        ))
    }

    pub fn from_refresh_token(refresh_token: &str) -> Result<(Self, RefreshToken)> {
        let (client, tokens) = auth::from_refresh_token(refresh_token)?;

        Ok((
            Self {
                client,
                access_token: tokens.access_token,
                refresh_token: tokens.refresh_token.clone(),
            },
            RefreshToken(tokens.refresh_token),
        ))
    }

    // To be used primarily when a download location is no longer valid
    // or when refreshing the collection fails (not sure when this will happen)
    pub fn refresh(&mut self) -> Result<()> {
        todo!()
    }

    // TODO: would be fun to turn this into an iter, maybe an async iter
    pub fn get_collection(&self, page_size: usize) -> Result<Vec<Item>> {
        let mut offset = String::new();
        let mut items: Vec<Item> = Vec::new();
        loop {
            let response = self.get_collection_page(page_size, &offset)?;
            let token = response
                .items
                .last()
                .map_or(String::new(), |i| i.token.clone());
            items.extend(response.items);
            if token.is_empty() {
                break;
            }
            offset = token;
        }
        Ok(items)
    }

    // Note: offset param used for paging
    fn get_collection_page(&self, page_size: usize, offset: &str) -> Result<CollectionResponse> {
        let mut query = vec![
            ("page_size", page_size.to_string()),
            ("tralbum_type", "a".to_owned()),
            ("enc", "alac".to_owned()),
        ];
        if !offset.is_empty() {
            query.push(("offset", offset.to_owned()));
        }

        // Question: what does this endpoint return when the access token is invalid and/or expired?
        let collection_response = self
            .client
            .get("https://bandcamp.com/api/collectionsync/1/collection")
            .query(&query)
            .bearer_auth(self.access_token.clone())
            .send()?;

        Ok(collection_response.json::<CollectionResponse>()?)
    }
}

#[derive(Debug, Deserialize)]
pub struct CollectionResponse {
    pub items: Vec<Item>,
}

// TODO: remove or comment out unneeded fields
#[derive(Debug, Deserialize, Serialize)]
pub struct Item {
    pub tralbum_type: String,
    pub tralbum_id: u32,
    pub sale_item_type: String,
    pub title: String,
    pub tracks: Vec<Track>,
    pub band_info: BandInfo,
    pub token: String,
}

// TODO: remove or comment out unneeded fields (e.g., track_id)
#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Track {
    pub track_id: u32,
    pub title: String,
    pub hq_audio_url: String,
    pub track_number: u8,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct BandInfo {
    pub band_id: u32,
    pub name: String,
    pub bio: String,
    pub page_url: String,
}

#[derive(PartialEq, Clone)]
enum DownloadStatus {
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

struct LocalState {
    download_state: DownloadStatus,
}

pub struct Bandcamp {
    client: Option<BandcampClient>,
    // TODO: combine these into one Vec<(Item, LocalState)>
    collection: Vec<Item>,
    collection_state: Vec<LocalState>,
    album_state: ListState,
    // Bandcamp Client
    // Items
    // Login modal
}

impl Bandcamp {
    pub fn new() -> Self {
        let collection_path = PathBuf::from_str("collection.jsonl").unwrap();

        let collection: Vec<Item> = match File::open(&collection_path) {
            Ok(file) => read_lines_buf(file).unwrap(),
            Err(_) => vec![],
        };

        let collection_state = collection
            .iter()
            .map(|item| {
                let track_paths = item
                    .tracks
                    .iter()
                    .map(|track| to_file_path(&item, &track))
                    .collect::<Vec<PathBuf>>();

                let download_state = if track_paths.iter().all(|t| t.exists()) {
                    DownloadStatus::Downloaded
                } else {
                    DownloadStatus::NotDownloaded
                };

                LocalState { download_state }
            })
            .collect();

        let mut album_state = ListState::default();

        if collection.len() > 0 {
            album_state.select(Some(0));
        }

        Bandcamp {
            client: None,
            collection,
            collection_state,
            album_state,
        }
    }

    pub fn actions(&self) -> Vec<&'static str> {
        let mut actions = Vec::new();

        if self.client.is_none() {
            actions.push("'l' login");
        }

        actions
    }

    pub fn handle_key_event(&mut self, key: crossterm::event::KeyEvent) -> Option<Action> {
        // TODO: login modal input will take precedence over the below

        match key.code {
            KeyCode::Up => {
                // TODO: What happens if the list is empty?
                self.album_state.select_previous();
                None
            }
            KeyCode::Down => {
                self.album_state.select_next();
                None
            }
            KeyCode::Enter => {
                // TODO: will this panic when the collection is empty? Probably...
                let selected = self.album_state.selected().unwrap();
                let item = self.collection.get(selected).unwrap();
                let local_state = self.collection_state.get_mut(selected).unwrap();

                match local_state.download_state {
                    DownloadStatus::NotDownloaded => {
                        local_state.download_state = DownloadStatus::Downloading;
                        Some(Action::Download {
                            album_id: item.tralbum_id,
                            tracks: item
                                .tracks
                                .iter()
                                .map(|track| {
                                    (track.hq_audio_url.clone(), to_file_path(item, track))
                                })
                                .collect(),
                        })
                    }
                    DownloadStatus::Downloading => None,
                    DownloadStatus::Downloaded => Some(Action::Play(item.into())),
                    DownloadStatus::DownloadFailed => todo!("Prompt login refresh"),
                }
            }
            KeyCode::Char('d') => todo!("download all that aren't downloaded"),
            _ => None,
        }
    }

    pub fn set_failed(&mut self, id: u32) {
        if let Some(index) = self
            .collection
            .iter()
            .position(|album| album.tralbum_id == id)
        {
            self.collection_state[index].download_state = DownloadStatus::DownloadFailed;
        }
    }

    pub fn set_downloaded(&mut self, id: u32) -> Option<Album> {
        if let Some(index) = self
            .collection
            .iter()
            .position(|album| album.tralbum_id == id)
        {
            self.collection_state[index].download_state = DownloadStatus::Downloaded;
            Some((&self.collection[index]).into())
        } else {
            None
        }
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
    // TODO: download path should definitely be partially built by some safe absolute path, (and hopefully) configurable
    let mut path = PathBuf::from(format!("./bandcamp/{band_name}/{album_title}"));

    let mut track_title = track.title.clone();
    track_title.retain(filename_safe_char);
    path.push(format!("{:02} - {track_title}.mp3", track.track_number));
    path
}

impl Widget for &mut Bandcamp {
    fn render(self, area: ratatui::prelude::Rect, buf: &mut ratatui::prelude::Buffer)
    where
        Self: Sized,
    {
        let album_titles = self
            .collection
            .iter()
            .enumerate()
            .map(|(index, album)| {
                let icon = match self.collection_state.get(index).unwrap().download_state {
                    DownloadStatus::NotDownloaded => '💾',
                    DownloadStatus::Downloading => '⏳',
                    DownloadStatus::Downloaded => '✅',
                    DownloadStatus::DownloadFailed => '🚨',
                };
                format!("{} {icon}", album.title.clone())
            })
            .collect::<Vec<String>>();

        let list = List::new(album_titles)
            .block(Block::bordered())
            .highlight_symbol(">");

        StatefulWidget::render(list, area, buf, &mut self.album_state);
    }
}
