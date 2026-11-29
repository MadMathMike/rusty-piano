use anyhow::Result;
use rodio::OutputStreamBuilder;
use rusty_piano::app::App;
use std::thread;
use std::time::Duration;

fn main() -> Result<()> {
    // Puts the terminal in raw mode, which disables line buffering (so rip to ctrl+c response)
    let mut terminal = ratatui::init();

    // Sound gets killed when this is dropped, so it has to live as long as the whole app.
    let stream_handle = OutputStreamBuilder::open_default_stream()?;
    // In testing, 2 thread wasn't any faster than 1 threads
    // That could change with sufficient concurrent downloads,
    // but I kind of like the idea of limiting the number of threads.
    let download_runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let mut app = App::new(&stream_handle, download_runtime);

    let ui_thread_mpsc_tx = app.clone_sender();

    // TODO: error handling. If this input thread panics, how do I notify the main thread and exit the application?
    thread::spawn(move || {
        loop {
            if let crossterm::event::Event::Key(key_event) = crossterm::event::read().unwrap() {
                ui_thread_mpsc_tx
                    .send(rusty_piano::events::Event::Input(key_event))
                    .unwrap();
            }
        }
    });

    while !app.exit {
        terminal.draw(|frame| app.draw(frame))?;

        app.handle_next_event()?;

        // 16 milliseconds should yield about 60 FPS (assuming events are handled fast enough, of course)
        thread::sleep(Duration::from_millis(16));
    }

    // Returns the terminal back to normal mode
    ratatui::restore();

    Ok(())
}
