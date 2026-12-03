use crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Layout, Position, Rect, Size},
    widgets::{Block, Clear, Paragraph, Widget},
};
use tui_input::{Input, backend::crossterm::EventHandler};

pub struct Credentials {
    pub username: String,
    // TODO: consider wrapping this in "secret" so we don't accidentally log it anywhere
    pub password: String,
}

pub enum Action {
    Close,
    Submit(Credentials),
}

#[derive(Default, PartialEq, Copy, Clone)]
enum Focus {
    #[default]
    Username,
    Password,
}

impl Focus {
    fn next(self) -> Self {
        match self {
            Focus::Username => Focus::Password,
            Focus::Password => Focus::Username,
        }
    }

    fn prev(self) -> Self {
        match self {
            Focus::Username => Focus::Password,
            Focus::Password => Focus::Username,
        }
    }
}

pub struct LoginModal {
    username_input: TextField,
    password_input: TextField,
    focus: Focus,
    cursor_position: Option<Position>,
}

impl LoginModal {
    pub const SIZE: Size = Size {
        width: 40,
        height: 8,
    };

    pub fn new() -> Self {
        Self {
            username_input: TextField::new("username"),
            password_input: TextField::new("password"),
            focus: Focus::Username,
            cursor_position: None,
        }
    }

    pub fn cursor_position(&self) -> Option<Position> {
        self.cursor_position
    }

    pub fn handle_key_event(&mut self, key: KeyEvent) -> Option<Action> {
        match key.code {
            KeyCode::Esc => return Some(Action::Close),
            KeyCode::Tab => self.focus = self.focus.next(),
            KeyCode::BackTab => self.focus = self.focus.prev(),
            KeyCode::Enter => {
                // TODO: Show error message along with the below,
                // or style the inputs in some way to highlight that
                // they're empty as we set focus to them.
                // TODO: If username is empty, set focus to username
                // Else if password is empty, set focus to password
                // Else return submit
                return Some(Action::Submit(Credentials {
                    username: self.username_input.value().to_owned(),
                    password: self.password_input.value().to_owned(),
                }));
            }
            _ => match self.focus {
                Focus::Username => self.username_input.handle_key_event(key),
                Focus::Password => self.password_input.handle_key_event(key),
            },
        }

        None
    }
}

impl Widget for &mut LoginModal {
    fn render(self, area: Rect, buf: &mut Buffer) {
        Clear.render(area, buf);

        let block = Block::bordered().title("login");
        (&block).render(area, buf);

        let [username_area, password_area] =
            Layout::vertical([Constraint::Length(3), Constraint::Length(3)])
                .areas(block.inner(area));
        // TODO: figure out a way to highlight which input has focus
        // The cursor is sufficient on my computers, but other cursors
        // might not draw sufficient attention.
        self.username_input.render(username_area, buf);
        self.password_input.render(password_area, buf);

        self.cursor_position = Some(match self.focus {
            Focus::Username => self.username_input.cursor_position(username_area),
            Focus::Password => self.password_input.cursor_position(password_area),
        })
    }
}

struct TextField {
    title: &'static str,
    input: Input,
    // TODO: look into how to toggle this between hidden password entry
    // (e.g., ******) and plain text (e.g., myP@ssword!)
    // masked: bool,
}

impl TextField {
    fn new(title: &'static str) -> Self {
        Self {
            title,
            input: Input::default(),
        }
    }

    fn value(&self) -> &str {
        self.input.value()
    }

    fn block(&self) -> Block<'static> {
        Block::bordered().title(self.title)
    }

    fn scroll(&self, input_area: Rect) -> usize {
        self.input
            .visual_scroll(input_area.width.saturating_sub(1) as usize)
    }

    fn cursor_position(&self, area: Rect) -> Position {
        let input_area = self.block().inner(area);
        let x_pos = self
            .input
            .visual_cursor()
            .saturating_sub(self.scroll(input_area));
        Position {
            x: input_area.x + x_pos as u16,
            y: input_area.y,
        }
    }

    /// Do not pass navigation key presses to this handler.
    /// It should only handle text to be treated as the input value.
    fn handle_key_event(&mut self, key: KeyEvent) {
        self.input.handle_event(&Event::Key(key));
    }
}

impl Widget for &TextField {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let block = self.block();
        Paragraph::new(self.input.value())
            .scroll((0, self.scroll(block.inner(area)) as u16))
            .block(block)
            .render(area, buf);
    }
}
