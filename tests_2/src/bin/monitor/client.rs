use color_eyre::eyre::Result;
use crossterm::event::{Event, EventStream, KeyCode, KeyEventKind};
use futures::StreamExt;
use ratatui::{
    DefaultTerminal, Frame,
    layout::{Constraint, Layout},
    widgets::{Block, List, ListItem, Paragraph},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
    sync::mpsc,
};

use crate::common::{ADDR, is_quit};

enum ClientEvent {
    Connected,
    Failed(String),
    Message(String),
    Disconnected,
}

struct ClientState {
    status: String,
    messages: Vec<String>,
    input: String,
}

pub async fn run_client(terminal: &mut DefaultTerminal) -> Result<()> {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let (out_tx, out_rx) = mpsc::unbounded_channel::<String>();
    tokio::spawn(connect(tx, out_rx));

    let mut state = ClientState {
        status: format!("connecting to {ADDR}..."),
        messages: Vec::new(),
        input: String::new(),
    };
    let mut events = EventStream::new();

    loop {
        terminal.draw(|frame| render_client(frame, &state))?;

        tokio::select! {
            Some(ev) = rx.recv() => match ev {
                ClientEvent::Connected => state.status = format!("connected to {ADDR}"),
                ClientEvent::Failed(e) => state.status = format!("connection failed: {e}"),
                ClientEvent::Message(m) => state.messages.push(m),
                ClientEvent::Disconnected => state.status = "disconnected".into(),
            },
            maybe_event = events.next() => match maybe_event {
                Some(Ok(event)) if is_quit(&event) => return Ok(()),
                Some(Ok(Event::Key(key))) if  key.kind == KeyEventKind::Press => match key.code {
                    KeyCode::Enter => {
                        let text = state.input.trim().to_string();
                        if !text.is_empty() {
                            if out_tx.send(text).is_ok() {
                                state.input.clear();
                            } else {
                                state.messages.push("* not connected, message not sent".into());
                            }
                        }
                    }
                    KeyCode::Backspace => {
                        state.input.pop();
                    }
                    KeyCode::Char(c) => state.input.push(c),
                    _ => {}
                }
                Some(Err(e)) => return Err(e.into()),
                None => return Ok(()),
                _ => {}
            },
        }
    }
}

async fn connect(
    tx: mpsc::UnboundedSender<ClientEvent>,
    mut out_rx: mpsc::UnboundedReceiver<String>,
) {
    let stream = match TcpStream::connect(ADDR).await {
        Ok(s) => s,
        Err(e) => {
            let _ = tx.send(ClientEvent::Failed(e.to_string()));
            return;
        }
    };
    let _ = tx.send(ClientEvent::Connected);

    let (reader, mut writer) = stream.into_split();
    let mut lines = BufReader::new(reader).lines();

    loop {
        tokio::select! {
            line = lines.next_line() => match line {
                Ok(Some(l)) => {
                    let _ = tx.send(ClientEvent::Message(l));
                }
                _ => break,
            },
            Some(text) = out_rx.recv() => {
                if writer.write_all(format!("{text}\n").as_bytes()).await.is_err() {
                    break;
                }
            }
        }
    }

    let _ = tx.send(ClientEvent::Disconnected);
}

fn render_client(frame: &mut Frame, state: &ClientState) {
    let [top, middle, bottom] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(0),
        Constraint::Length(3),
    ])
    .areas(frame.area());

    frame.render_widget(
        Paragraph::new(state.status.as_str()).block(Block::bordered().title("Status (Esc: quit)")),
        top,
    );

    let visible = middle.height.saturating_sub(2) as usize;
    let skip = state.messages.len().saturating_sub(visible);
    let list = List::new(
        state
            .messages
            .iter()
            .skip(skip)
            .map(|m| ListItem::new(m.as_str())),
    )
    .block(Block::bordered().title("Messages"));
    frame.render_widget(list, middle);

    frame.render_widget(
        Paragraph::new(state.input.as_str())
            .block(Block::bordered().title("Message (Enter: send)")),
        bottom,
    );

    let cursor_x = (bottom.x + 1 + state.input.chars().count() as u16)
        .min(bottom.x + bottom.width.saturating_sub(2));
    frame.set_cursor_position((cursor_x, bottom.y + 1));
}
