#[path = "frame.rs"]
mod frame;
use frame::Frame;

use std::{
    io,
    sync::{Arc, Mutex},
};

use rhenium_core::SubmissionId;
use tokio::{
    io::{self as aio, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::watch,
    task::JoinHandle,
};

use super::{isolated_amqp_url, TestResult};

#[derive(Clone, Copy)]
pub enum Fault {
    Hold { worker: Option<usize>, after: u64 },
    Lose { initialized: usize },
    HangInit { worker: usize },
}

#[derive(Debug, Default, Clone)]
pub struct Stream {
    channel: u16,
    pub published: Vec<SubmissionId>,
    pub confirmed: u64,
    pub closed: bool,
}

#[derive(Default)]
struct Trace {
    streams: Vec<Stream>,
}

pub struct Proxy {
    task: JoinHandle<io::Result<()>>,
    pub url: String,
    trace: Arc<Mutex<Trace>>,
    release: watch::Sender<bool>,
}

impl Proxy {
    pub async fn start(fault: Fault) -> TestResult<Self> {
        let url = isolated_amqp_url()?;
        let (prefix, vhost) = url.rsplit_once('/').ok_or("missing test vhost")?;
        let (auth, upstream) = prefix
            .rsplit_once('@')
            .ok_or("missing test AMQP credentials and address")?;
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("{auth}@{}/{vhost}", listener.local_addr()?);
        let trace = Arc::new(Mutex::new(Trace::default()));
        let (release, gate) = watch::channel(false);
        let shared = Arc::clone(&trace);
        let upstream = upstream.to_owned();
        let task = tokio::spawn(async move {
            let (client, _) = listener.accept().await?;
            let mut broker = TcpStream::connect(upstream).await?;
            client.set_nodelay(true)?;
            broker.set_nodelay(true)?;
            let (mut client_read, client_write) = client.into_split();
            // The AMQP protocol preamble precedes the frame stream.
            let mut preamble = [0; 8];
            client_read.read_exact(&mut preamble).await?;
            broker.write_all(&preamble).await?;
            let (broker_read, broker_write) = broker.into_split();
            tokio::try_join!(
                client_to_broker(client_read, broker_write, &shared),
                broker_to_client(broker_read, client_write, &shared, fault, gate),
            )?;
            Ok(())
        });
        Ok(Self {
            task,
            url,
            trace,
            release,
        })
    }

    pub fn streams(&self) -> TestResult<Vec<Stream>> {
        Ok(self
            .trace
            .lock()
            .map_err(|_| "AMQP fixture trace lock poisoned")?
            .streams
            .clone())
    }

    pub fn release(&self) {
        self.release.send_replace(true);
    }
}

impl Drop for Proxy {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn client_to_broker(
    mut reader: impl AsyncRead + Unpin,
    mut writer: impl AsyncWrite + Unpin,
    trace: &Mutex<Trace>,
) -> io::Result<()> {
    while let Some(frame) = Frame::read(&mut reader).await? {
        record_client_frame(&frame, trace)?;
        frame.write(&mut writer).await?;
    }
    Ok(())
}

fn record_client_frame(frame: &Frame, trace: &Mutex<Trace>) -> io::Result<()> {
    let mut state = trace
        .lock()
        .map_err(|_| io::Error::other("fixture trace lock poisoned"))?;
    if let Some(stream) = state
        .streams
        .iter_mut()
        .rfind(|stream| stream.channel == frame.channel())
    {
        if let Some(id) = frame.task_id() {
            stream.published.push(id);
        }
        stream.closed |= frame.method() == Some((20, 40));
    }
    Ok(())
}

async fn broker_to_client(
    reader: impl AsyncRead + Unpin + Send + 'static,
    mut writer: impl AsyncWrite + Unpin,
    trace: &Mutex<Trace>,
    fault: Fault,
    mut gate: watch::Receiver<bool>,
) -> io::Result<()> {
    let (tx, mut frames) = tokio::sync::mpsc::channel(32);
    let reader = aio::BufReader::new(reader);
    // Keep frame reads outside select so releasing the gate never interrupts a partial read.
    let receive = async move {
        let mut reader = reader;
        while let Some(frame) = Frame::read(&mut reader).await? {
            if tx.send(frame).await.is_err() {
                break;
            }
        }
        Ok::<(), io::Error>(())
    };
    let send = async {
        let mut held = Vec::new();
        let mut released = false;
        loop {
            let frame = tokio::select! {
                _ = gate.changed(), if !released => {
                    for frame in held.drain(..) {
                        let frame: Frame = frame;
                        write_to_client(frame, &mut writer, trace).await?;
                    }
                    released = true;
                    continue;
                }
                frame = frames.recv() => frame,
            };
            let Some(mut frame) = frame else {
                return Ok(());
            };
            let action = frame_action(&mut frame, trace, fault, released)?;
            match action {
                Action::Send => write_to_client(frame, &mut writer, trace).await?,
                Action::Hold => held.push(frame),
                Action::Discard => {}
            }
        }
    };
    tokio::try_join!(receive, send)?;
    Ok(())
}

enum Action {
    Send,
    Hold,
    Discard,
}

fn frame_action(
    frame: &mut Frame,
    trace: &Mutex<Trace>,
    fault: Fault,
    released: bool,
) -> io::Result<Action> {
    let mut trace = trace
        .lock()
        .map_err(|_| io::Error::other("fixture trace lock poisoned"))?;
    if frame.method() == Some((85, 11)) {
        let position = trace.streams.len();
        trace.streams.push(Stream {
            channel: frame.channel(),
            ..Stream::default()
        });
        return Ok(match (position.checked_sub(1), fault) {
            (Some(worker), Fault::HangInit { worker: target }) if worker == target => {
                Action::Discard
            }
            (Some(worker), Fault::Lose { initialized }) if worker >= initialized => Action::Discard,
            _ => Action::Send,
        });
    }
    let Some(tag) = frame.ack_tag() else {
        return Ok(Action::Send);
    };
    let Some(position) = trace
        .streams
        .iter()
        .rposition(|stream| stream.channel == frame.channel())
    else {
        return Ok(Action::Send);
    };
    let Some(worker) = position.checked_sub(1) else {
        return Ok(Action::Send);
    };
    Ok(match fault {
        Fault::Hold {
            worker: target,
            after,
        } if !released && target.is_none_or(|target| target == worker) && tag > after => {
            Action::Hold
        }
        Fault::Lose { .. } if trace.streams[position].confirmed != 0 => Action::Discard,
        Fault::Lose { .. } => {
            frame.limit_to_first_ack();
            Action::Send
        }
        _ => Action::Send,
    })
}

async fn write_to_client(
    frame: Frame,
    writer: &mut (impl AsyncWrite + Unpin),
    trace: &Mutex<Trace>,
) -> io::Result<()> {
    if let Some(tag) = frame.ack_tag() {
        let mut trace = trace
            .lock()
            .map_err(|_| io::Error::other("fixture trace lock poisoned"))?;
        if let Some(stream) = trace
            .streams
            .iter_mut()
            .rfind(|stream| stream.channel == frame.channel())
        {
            stream.confirmed = stream.confirmed.max(tag);
        }
    }
    frame.write(writer).await
}
