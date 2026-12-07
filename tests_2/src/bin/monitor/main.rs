use color_eyre::eyre::Result;
use crossterm::event::{self, Event, KeyCode};
use ratatui::{
    DefaultTerminal,
    widgets::{Block, List, ListItem},
};

mod client;
mod common;
mod server;

enum Mode {
    Client,
    Server,
}

#[tokio::main]
async fn main() -> Result<()> {
    color_eyre::install()?;
    let terminal = ratatui::init();

    let result = run(terminal).await;

    ratatui::restore();
    result
}

async fn run(mut terminal: DefaultTerminal) -> Result<()> {
    let Some(mode) = select_mode(&mut terminal).await? else {
        return Ok(());
    };

    match mode {
        Mode::Client => client::run_client(&mut terminal).await,
        Mode::Server => server::run_server(&mut terminal).await,
    }
}

async fn select_mode(terminal: &mut DefaultTerminal) -> Result<Option<Mode>> {
    let mut is_client = true;

    loop {
        terminal.draw(|frame| {
            let client_mark = if is_client { "[x]" } else { "[ ]" };
            let server_mark = if is_client { "[ ]" } else { "[x]" };

            let list = List::new([
                ListItem::new(format!("{client_mark} client")),
                ListItem::new(format!("{server_mark} server")),
            ])
            .block(Block::bordered().title("Choose mode:"));

            frame.render_widget(list, frame.area());
        })?;

        if let Event::Key(key) = event::read()? {
            match key.code {
                KeyCode::Up => is_client = true,
                KeyCode::Down => is_client = false,
                KeyCode::Tab => is_client = !is_client,
                KeyCode::Enter => {
                    return Ok(Some(if is_client {
                        Mode::Client
                    } else {
                        Mode::Server
                    }));
                }
                KeyCode::Char('q') | KeyCode::Esc => return Ok(None),
                _ => {}
            }
        }
    }
}
