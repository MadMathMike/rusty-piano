use crossterm::event::KeyCode;
use ratatui::widgets::{Block, List, ListState, StatefulWidget, Widget};
use std::fs::File;
use std::path::{Path, PathBuf};

use crate::bandcamp::api::*;
use crate::json_l::read_lines_buf;
use crate::player::Album;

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

pub struct Bandcamp {
    client: Option<BandcampClient>,
    collection: Vec<ItemViewModel>,
    album_state: ListState,
}

impl Bandcamp {
    pub fn new(data_local_dir: &Path) -> Self {
        // TODO: retain this collection path for writing to the collection later
        let mut collection_path = PathBuf::from(data_local_dir);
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
            client: None,
            collection,
            album_state,
        }
    }

    // TODO: change this to an iter instead of a Vec
    // Is there a "yield return" concept in Rust? 🤔
    pub fn actions(&self) -> Vec<&'static str> {
        let mut actions = Vec::new();

        if self.client.is_none() {
            actions.push("'l' login");
        }

        if !self.collection.is_empty() {
            actions.push("'↑/↓' select album");
            actions.push("'↵' play album")
        }

        actions
    }

    pub fn handle_key_event(&mut self, key: crossterm::event::KeyEvent) -> Option<Action> {
        // TODO: login modal input will take precedence over the below

        match key.code {
            KeyCode::Up => {
                self.album_state.select_previous();
                None
            }
            KeyCode::Down => {
                self.album_state.select_next();
                None
            }
            KeyCode::Enter => {
                if let Some(selected) = self.album_state.selected() {
                    let item_view_model = self.collection.get_mut(selected).unwrap();
                    let item = &item_view_model.item;

                    match item_view_model.download_state {
                        DownloadState::NotDownloaded => {
                            item_view_model.download_state = DownloadState::Downloading;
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
                        DownloadState::Downloading => None,
                        DownloadState::Downloaded => {
                            Some(Action::Play((&item_view_model.item).into()))
                        }
                        DownloadState::DownloadFailed => todo!("Prompt login refresh"),
                    }
                } else {
                    None
                }
            }
            KeyCode::Char('d') => todo!("download all that aren't downloaded"),
            KeyCode::Char('l') => todo!("open login modal"),
            _ => None,
        }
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

// TODO: remove this once login modal is built
// fn login() -> Result<(BandcampClient, RefreshToken)> {
//     let mut client = None;
//     while client.is_none() {
//         println!("Bandcamp username:");
//         let mut input = String::new();
//         std::io::stdin().read_line(&mut input)?;
//         let username = input.trim_end().to_owned();

//         println!("Password:");
//         let password = rpassword::read_password()?;

//         match BandcampClient::from_credentials(&username, &password) {
//             Ok(c) => client = Some(c),
//             Err(err) => println!("{err:?}"),
//         }
//     }

//     Ok(client.unwrap())
// }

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

// TODO: remove all this once login and re-auth has been built
// const REFRESH_TOKEN_KEY: &str = "bandcamp-refresh-token";
// let (bandcamp_client, refresh_token) = {
//     if let Ok(token) = secrets::retrieve(REFRESH_TOKEN_KEY) {
//         match BandcampClient::from_refresh_token(&token) {
//             Ok(bandcamp_client) => bandcamp_client,
//             Err(_) => login()?,
//         }
//     } else {
//         login()?
//     }
// };

// secrets::store(REFRESH_TOKEN_KEY, refresh_token.as_ref())?;
// let collection_path = PathBuf::from_str("collection.jsonl")?;

impl Widget for &mut Bandcamp {
    fn render(self, area: ratatui::prelude::Rect, buf: &mut ratatui::prelude::Buffer)
    where
        Self: Sized,
    {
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
    }
}
