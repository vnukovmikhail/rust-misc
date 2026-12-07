use color_eyre::eyre::Result;
use crossterm::event::EventStream;
use futures::StreamExt;
use ratatui::{
    DefaultTerminal, Frame,
    layout::{Constraint, Layout},
    widgets::{Block, List, ListItem, Paragraph},
};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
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
}

pub async fn run_client(terminal: &mut DefaultTerminal) -> Result<()> {
    let (tx, mut rx) = mpsc::unbounded_channel();
    tokio::spawn(connect(tx));

    let mut state = ClientState {
        status: format!("connecting to {ADDR}..."),
        messages: Vec::new(),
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
                Some(Err(e)) => return Err(e.into()),
                None => return Ok(()),
                _ => {}
            },
        }
    }
}

async fn connect(tx: mpsc::UnboundedSender<ClientEvent>) {
    let stream = match TcpStream::connect(ADDR).await {
        Ok(s) => s,
        Err(e) => {
            let _ = tx.send(ClientEvent::Failed(e.to_string()));
            return;
        }
    };
    let _ = tx.send(ClientEvent::Connected);

    let mut lines = BufReader::new(stream).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let _ = tx.send(ClientEvent::Message(line));
    }
    let _ = tx.send(ClientEvent::Disconnected);
}

fn render_client(frame: &mut Frame, state: &ClientState) {
    let [top, bottom] =
        Layout::vertical([Constraint::Length(3), Constraint::Min(0)]).areas(frame.area());

    frame.render_widget(
        Paragraph::new(state.status.as_str()).block(Block::bordered().title("Status (q: quit)")),
        top,
    );

    let visible = bottom.height.saturating_sub(2) as usize;
    let skip = state.messages.len().saturating_sub(visible);
    let list = List::new(
        state
            .messages
            .iter()
            .skip(skip)
            .map(|m| ListItem::new(m.as_str())),
    )
    .block(Block::bordered().title("Messages"));
    frame.render_widget(list, bottom);
}
