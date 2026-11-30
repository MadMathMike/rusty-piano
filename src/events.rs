use crossterm::event::KeyEvent;

pub enum Event {
    Input(KeyEvent),
    InputError(anyhow::Error),
    AlbumDownloaded(u32),
    AlbumDownLoadFailed(u32, anyhow::Error),
}
