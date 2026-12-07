use std::net::SocketAddr;

use color_eyre::eyre::Result;
use crossterm::event::{self, Event, EventStream, KeyCode, KeyEventKind};
use futures::StreamExt;
use ratatui::{
    DefaultTerminal, Frame,
    layout::{Constraint, Layout},
    widgets::{Block, List, ListItem, Paragraph},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    sync::mpsc,
};

const ADDR: &str = "0.0.0.0:8080";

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
        Mode::Client => run_client(&mut terminal).await,
        Mode::Server => run_server(&mut terminal).await,
    }
}

fn is_quit(event: &Event) -> bool {
    matches!(
        event,
        Event::Key(key) if key.kind == KeyEventKind::Press && key.code == KeyCode::Char('q')
    )
}

enum ServerEvent {
    Connected(SocketAddr),
    Disconnected(SocketAddr),
}

#[derive(Default)]
struct ServerState {
    clients: Vec<SocketAddr>,
    log: Vec<String>,
}

async fn run_server(terminal: &mut DefaultTerminal) -> Result<()> {
    let listener = TcpListener::bind(ADDR).await?;
    let (tx, mut rx) = mpsc::unbounded_channel();
    tokio::spawn(accept_loop(listener, tx));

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
                }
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

async fn accept_loop(listener: TcpListener, tx: mpsc::UnboundedSender<ServerEvent>) {
    while let Ok((stream, addr)) = listener.accept().await {
        let _ = tx.send(ServerEvent::Connected(addr));
        tokio::spawn(handle_connection(stream, addr, tx.clone()));
    }
}

async fn handle_connection(
    stream: TcpStream,
    addr: SocketAddr,
    tx: mpsc::UnboundedSender<ServerEvent>,
) {
    let (reader, mut writer) = stream.into_split();
    let _ = writer
        .write_all(format!("Welcome! You are {addr}\n").as_bytes())
        .await;

    let mut lines = BufReader::new(reader).lines();
    while let Ok(Some(_line)) = lines.next_line().await {}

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

async fn run_client(terminal: &mut DefaultTerminal) -> Result<()> {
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
