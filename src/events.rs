use crossterm::event::KeyEvent;

pub enum Event {
    Input(KeyEvent),
    InputError(anyhow::Error),
    AlbumDownloaded(u32),
    AlbumDownLoadFailed(u32, anyhow::Error),
    // TODO
    // AuthSuccessful(OAuthResponse),
    // AuthFailed(Credentials, Error), // TODO: put error details in here
}
