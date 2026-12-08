use std::net::SocketAddr;

use color_eyre::eyre::Result;
use crossterm::event::EventStream;
use futures::StreamExt;
use ratatui::{
    DefaultTerminal, Frame,
    layout::{Constraint, Layout},
    widgets::{Block, List, ListItem},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    sync::{broadcast, mpsc},
};

use crate::common::{ADDR, is_quit};

enum ServerEvent {
    Connected(SocketAddr),
    Disconnected(SocketAddr),
    Message(String),
}

#[derive(Default)]
struct ServerState {
    clients: Vec<SocketAddr>,
    log: Vec<String>,
}

pub async fn run_server(terminal: &mut DefaultTerminal) -> Result<()> {
    let listener = TcpListener::bind(ADDR).await?;
    let (tx, mut rx) = mpsc::unbounded_channel();
    let (chat_tx, _) = broadcast::channel(100);
    tokio::spawn(accept_loop(listener, tx, chat_tx));

    let mut state = ServerState::default();
    state.log.push(format!("listening on {ADDR}"));

    let mut events = EventStream::new();

    loop {
        terminal.draw(|frame| render_server(frame, &state))?;

        tokio::select! {
            Some(ev) = rx.recv() => match ev {
                ServerEvent::Connected(addr) => {
                    state.clients.push(addr);
                    state.log.push(format!("{addr} connected"));
                },
                ServerEvent::Disconnected(addr) => {
                    state.clients.retain(|a| *a != addr);
                    state.log.push(format!("{addr} disconnected"));
                },
                ServerEvent::Message(msg) => state.log.push(msg),
            },
            maybe_event = events.next() => match maybe_event {
                Some(Ok(event)) if is_quit(&event) => return Ok(()),
                Some(Err(e)) => return Err(e.into()),
                None => return Ok(()),
                _ => {}
            }
        }
    }
}

async fn accept_loop(
    listener: TcpListener,
    tx: mpsc::UnboundedSender<ServerEvent>,
    chat_tx: broadcast::Sender<String>,
) {
    while let Ok((stream, addr)) = listener.accept().await {
        let _ = tx.send(ServerEvent::Connected(addr));
        tokio::spawn(handle_connection(stream, addr, tx.clone(), chat_tx.clone()));
    }
}

async fn handle_connection(
    stream: TcpStream,
    addr: SocketAddr,
    tx: mpsc::UnboundedSender<ServerEvent>,
    chat_tx: broadcast::Sender<String>,
) {
    let mut chat_rx = chat_tx.subscribe();
    let (reader, mut writer) = stream.into_split();
    let _ = writer
        .write_all(format!("Welcome! You are {addr}\n").as_bytes())
        .await;

    let mut lines = BufReader::new(reader).lines();

    loop {
        tokio::select! {
            line = lines.next_line() => match line {
                Ok(Some(text)) => {
                   let text = text.trim();
                   if text.is_empty() {
                      continue;
                   }
                   let msg = format!("{addr}: {text}");
                   let _ = tx.send(ServerEvent::Message(msg.clone()));
                   let _ = chat_tx.send(msg);
                }
                _ => break,
            },
            msg = chat_rx.recv() => match msg {
                Ok(m) => {
                    if writer.write_all(format!("{m}\n").as_bytes()).await.is_err() {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    }

    let _ = tx.send(ServerEvent::Disconnected(addr));
}

fn render_server(frame: &mut Frame, state: &ServerState) {
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(30), Constraint::Percentage(70)])
            .areas(frame.area());

    let clients = List::new(state.clients.iter().map(|a| ListItem::new(a.to_string())))
        .block(Block::bordered().title(format!("Clients ({})", state.clients.len())));
    frame.render_widget(clients, left);

    let visible = right.height.saturating_sub(2) as usize;
    let skip = state.log.len().saturating_sub(visible);
    let log = List::new(
        state
            .log
            .iter()
            .skip(skip)
            .map(|l| ListItem::new(l.as_str())),
    )
    .block(Block::bordered().title("Server log (q: quit)"));
    frame.render_widget(log, right);
}
