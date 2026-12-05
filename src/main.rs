use anyhow::{Context, Result};
use directories::ProjectDirs;
use ratatui::DefaultTerminal;
use rusty_piano::app::App;
use rusty_piano::bandcamp::Bandcamp;
use rusty_piano::download_manager::DownloadManager;
use rusty_piano::events::Event;
use rusty_piano::player::Player;
use std::fs;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const TARGET_FPS: u64 = 30;
const FRAME_TIME: Duration = Duration::from_nanos(1_000_000_000 / TARGET_FPS);

fn main() -> Result<()> {
    let project_dirs = ProjectDirs::from("dev", "rusty-piano", "rusty-piano")
        .context("no valid home directory path could be retrieved from the operating system")?;

    let data_local_dir = project_dirs.data_local_dir().to_path_buf();

    fs::create_dir_all(&data_local_dir)?;

    // In testing, 2 thread wasn't any faster than 1 threads
    // That could change with sufficient concurrent downloads,
    // but I kind of like the idea of limiting the number of threads.
    let download_runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();

    let (mpsc_tx, mpsc_rx) = mpsc::channel();
    let download_manager = DownloadManager::new(mpsc_tx.clone(), download_runtime);
    let player = Player::new()?;
    let bandcamp = Bandcamp::new(data_local_dir, mpsc_tx.clone());
    let app = App::new(download_manager, player, bandcamp);

    // Note: move the mpsc_tx variable into this thread since it isn't
    // needed anywhere elese. We don't want main to hold an extra reference.
    spawn_input_thread(mpsc_tx);

    ratatui::run(|terminal| run_app(terminal, mpsc_rx, app))
}

fn spawn_input_thread(mpsc_tx: mpsc::Sender<Event>) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        loop {
            match crossterm::event::read() {
                Ok(crossterm::event::Event::Key(key_event)) => {
                    // is_err() will return true when the receiver is gone
                    // which is a likely sign the app is exiting, and we're
                    // okay to let this thread end. Very unlikely in practice.
                    if mpsc_tx.send(Event::Input(key_event)).is_err() {
                        break;
                    }
                }
                Ok(_) => {}
                Err(err) => {
                    let _ = mpsc_tx.send(Event::InputError(err.into()));
                    break;
                }
            }
        }
    })
}

fn run_app(
    terminal: &mut DefaultTerminal,
    mpsc_rx: mpsc::Receiver<Event>,
    mut app: App,
) -> Result<(), anyhow::Error> {
    let mut next_frame_deadline = Instant::now();

    Ok(while !app.exit {
        next_frame_deadline = (next_frame_deadline + FRAME_TIME).max(Instant::now());

        app.tick()?;

        terminal.draw(|frame| app.draw(frame))?;

        // A slow frame render can happen, so using a saturating duration to return
        // Duration::ZERO let's us break from the loop early to draw the next frame.
        let mut time_remaining = next_frame_deadline.saturating_duration_since(Instant::now());

        while !app.exit {
            // Time's up! Stop processing events and draw a frame!
            if time_remaining.is_zero() {
                break;
            }

            match mpsc_rx.recv_timeout(time_remaining) {
                Ok(event) => {
                    app.handle_event(event)?;

                    time_remaining = next_frame_deadline.saturating_duration_since(Instant::now());
                }
                // Time's up! Stop processing events and draw a frame!
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                // Only happens once all senders are dropped, which is unlikely to happen
                // before the app exits more naturally.
                Err(mpsc::RecvTimeoutError::Disconnected) => app.exit = true,
            }
        }
    })
}
