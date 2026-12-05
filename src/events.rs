use crossterm::event::KeyEvent;

use crate::auth::OAuthToken;

pub enum Event {
    Input(KeyEvent),
    InputError(anyhow::Error),
    AlbumDownloaded(u32),
    AlbumDownLoadFailed(u32, anyhow::Error),
    AuthSuccessful {
        access_token: OAuthToken,
        refresh_token: OAuthToken,
    },
    // AuthFailed(Credentials, Error), // TODO: put error details in here
}
