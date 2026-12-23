//! A connection to Steam itself, the way SteamDB keeps one (there with
//! SteamKit): a WebSocket to one of Steam's connection servers, signed in
//! anonymously, on which Steam's catalogue of products (PICS) is asked what
//! changed since change number N ([`Steam::changes`]).
//!
//! On the wire a WebSocket message is one Steam message: its number with the
//! top bit set, the size of its header, the header and the body, both
//! protobuf. Message 1 packs several others, gzipped. An answer names the
//! question's number (its "job"). Only the few fields used here are written
//! and read, so there is neither a protobuf crate nor generated code; the
//! field numbers are Valve's own
//! (`steammessages_clientserver_{login,appinfo}.proto`).

use std::collections::{BTreeMap, VecDeque};
use std::io::{self, Read};
use std::time::Duration;

use bytes::{Buf, BufMut, BytesMut};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

/// Steam's connection servers near the asking address, best first.
const SERVERS: &str = "https://api.steampowered.com/ISteamDirectory/GetCMListForConnect/v1/?cellid=0&cmtype=websockets&maxcount=20";
/// So many of them are tried.
const TRIES: usize = 3;
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(20);
const ANSWER_TIMEOUT: Duration = Duration::from_secs(20);
/// The largest message taken, also after unpacking.
const LARGEST: usize = 64 * 1024 * 1024;
const OK: u64 = 1;
const PROTOCOL: u64 = 65581;
/// "A Linux of some kind" (-203), as SteamKit says it.
const LINUX: u64 = -203i32 as u32 as u64;
/// Nobody in particular, in Steam's public universe.
const ANONYMOUS: u64 = 1 << 56 | 10 << 52;

/// Numbers of Steam's messages. An answer's is its question's plus one.
mod kind {
    pub const PROTOBUF: u32 = 0x8000_0000;
    pub const MULTI: u32 = 1;
    pub const JOB_FAILED: u32 = 113;
    pub const HEARTBEAT: u32 = 703;
    pub const SIGNED_IN: u32 = 751;
    pub const SIGNED_OUT: u32 = 757;
    pub const SIGN_IN: u32 = 5514;
    pub const CHANGES: u32 = 8901;
    pub const INFO: u32 = 8903;
    pub const HELLO: u32 = 9805;
}

// ---------------------------------------------------------------- protobuf

/// A protobuf message being written.
#[derive(Default)]
struct Message(Vec<u8>);

impl Message {
    fn varint(&mut self, mut value: u64) {
        while value >= 0x80 {
            self.0.push(value as u8 | 0x80);
            value >>= 7;
        }
        self.0.push(value as u8);
    }

    fn number(mut self, field: u32, value: u64) -> Self {
        self.varint(u64::from(field) << 3);
        self.varint(value);
        self
    }

    fn fixed(mut self, field: u32, value: u64) -> Self {
        self.varint(u64::from(field) << 3 | 1);
        self.0.extend_from_slice(&value.to_le_bytes());
        self
    }

    fn bytes(mut self, field: u32, value: &[u8]) -> Self {
        self.varint(u64::from(field) << 3 | 2);
        self.varint(value.len() as u64);
        self.0.extend_from_slice(value);
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Field<'a> {
    Number(u64),
    Bytes(&'a [u8]),
}

/// The fields of a message that was received, in order.
struct Fields<'a>(Vec<(u32, Field<'a>)>);

/// Takes a number off the front of `data`.
fn varint(data: &mut &[u8]) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..70).step_by(7) {
        let (&byte, rest) = data.split_first()?;
        *data = rest;
        value |= u64::from(byte & 0x7f).checked_shl(shift).unwrap_or(0);
        if byte < 0x80 {
            return Some(value);
        }
    }
    None
}

impl<'a> Fields<'a> {
    /// `None` when the message is damaged.
    fn read(mut data: &'a [u8]) -> Option<Self> {
        let mut out = Vec::new();
        while !data.is_empty() {
            let key = varint(&mut data)?;
            let value = match key & 7 {
                0 => Field::Number(varint(&mut data)?),
                1 => {
                    let (value, rest) = data.split_first_chunk::<8>()?;
                    data = rest;
                    Field::Number(u64::from_le_bytes(*value))
                }
                2 => {
                    let size = usize::try_from(varint(&mut data)?).ok()?;
                    let (value, rest) = data.split_at_checked(size)?;
                    data = rest;
                    Field::Bytes(value)
                }
                5 => {
                    let (value, rest) = data.split_first_chunk::<4>()?;
                    data = rest;
                    Field::Number(u32::from_le_bytes(*value).into())
                }
                _ => return None,
            };
            out.push((u32::try_from(key >> 3).ok()?, value));
        }
        Some(Self(out))
    }

    fn all(&self, wanted: u32) -> impl Iterator<Item = Field<'a>> {
        self.0
            .iter()
            .filter(move |(field, _)| *field == wanted)
            .map(|(_, value)| *value)
    }

    /// The last one counts, as protobuf says.
    fn number(&self, wanted: u32) -> Option<u64> {
        self.all(wanted)
            .filter_map(|value| match value {
                Field::Number(n) => Some(n),
                Field::Bytes(_) => None,
            })
            .last()
    }

    /// A number of 32 bits, 0 without one.
    fn id(&self, wanted: u32) -> u32 {
        self.number(wanted).unwrap_or(0) as u32
    }

    fn bytes(&self, wanted: u32) -> Option<&'a [u8]> {
        self.parts(wanted).last()
    }

    /// Every message or text with this number.
    fn parts(&self, wanted: u32) -> impl Iterator<Item = &'a [u8]> {
        self.all(wanted).filter_map(|value| match value {
            Field::Bytes(bytes) => Some(bytes),
            Field::Number(_) => None,
        })
    }
}

// --------------------------------------------------------------- WebSocket

/// The client's side of a WebSocket (RFC 6455), for whole messages.
struct Socket<S> {
    stream: S,
    input: BytesMut,
    output: BytesMut,
    /// The parts of a message that came so far.
    message: Vec<u8>,
}

/// One frame off the front of `input` once it is there whole: whether it is
/// its message's last, what it is, and its content.
fn frame(input: &mut BytesMut) -> io::Result<Option<(bool, u8, BytesMut)>> {
    let [first, second, ..] = input[..] else {
        return Ok(None);
    };
    // A server's frames are not masked, and no extension was asked for.
    if second & 0x80 != 0 || first & 0x70 != 0 {
        return Err(io::Error::other("Steam sent a frame that makes no sense"));
    }
    let (head, size) = match second {
        126 => match input.get(2..4) {
            Some(size) => (4, u64::from(u16::from_be_bytes([size[0], size[1]]))),
            None => return Ok(None),
        },
        127 => match input.get(2..10) {
            Some(size) => (10, size.iter().fold(0, |n, byte| n << 8 | u64::from(*byte))),
            None => return Ok(None),
        },
        size => (2, u64::from(size)),
    };
    let size = usize::try_from(size)
        .ok()
        .filter(|size| *size <= LARGEST)
        .ok_or_else(too_large)?;
    if input.len() < head + size {
        input.reserve(head + size - input.len());
        return Ok(None);
    }
    input.advance(head);
    let content = input.split_to(size);
    Ok(Some((first & 0x80 != 0, first & 0x0f, content)))
}

fn too_large() -> io::Error {
    io::Error::other("Steam sent a message of more than 64 MB")
}

impl<S: AsyncRead + AsyncWrite + Unpin> Socket<S> {
    fn new(stream: S) -> Self {
        Self {
            stream,
            input: BytesMut::new(),
            output: BytesMut::new(),
            message: Vec::new(),
        }
    }

    /// Puts a frame in line for [`Self::flush`]. A client's frames are
    /// masked: the RFC wants it.
    fn queue(&mut self, kind: u8, content: &[u8]) {
        let mask: [u8; 4] = rand::random();
        self.output.put_u8(0x80 | kind);
        match content.len() {
            size @ 0..=125 => self.output.put_u8(0x80 | size as u8),
            size @ 126..=0xffff => {
                self.output.put_u8(0x80 | 126);
                self.output.put_u16(size as u16);
            }
            size => {
                self.output.put_u8(0x80 | 127);
                self.output.put_u64(size as u64);
            }
        }
        self.output.put_slice(&mask);
        let masked = content.iter().zip(mask.iter().cycle()).map(|(b, m)| b ^ m);
        self.output.extend(masked);
    }

    /// Sends what is in line. When the caller stops waiting for it, the rest
    /// stays in line.
    async fn flush(&mut self) -> io::Result<()> {
        if !self.output.is_empty() {
            crate::http::net().record(0, self.output.len() as u64);
            self.stream.write_all_buf(&mut self.output).await?;
            self.stream.flush().await?;
        }
        Ok(())
    }

    /// The next message. Nothing of it is lost when the caller stops waiting
    /// for it (`select!`, a timeout).
    async fn receive(&mut self) -> io::Result<Vec<u8>> {
        loop {
            while let Some((last, kind, content)) = frame(&mut self.input)? {
                match kind {
                    // A message (text, bytes) or the next part of one.
                    0..=2 => {
                        if self.message.len() + content.len() > LARGEST {
                            return Err(too_large());
                        }
                        self.message.extend_from_slice(&content);
                        if last {
                            return Ok(std::mem::take(&mut self.message));
                        }
                    }
                    8 => return Err(io::Error::other("Steam ended the connection")),
                    // A ping: the same back.
                    9 => self.queue(10, &content),
                    _ => {}
                }
            }
            self.flush().await?;
            let got = self.stream.read_buf(&mut self.input).await?;
            crate::http::net().record(got as u64, 0);
            if got == 0 {
                return Err(io::Error::other("the connection to Steam broke"));
            }
        }
    }
}

// ------------------------------------------------------------------- Steam

/// One message of Steam's.
struct Packet {
    kind: u32,
    /// The question it answers.
    job: u64,
    steamid: u64,
    session: u64,
    body: Vec<u8>,
}

/// The messages in `data`: itself, or those it packs. `None` when it is
/// damaged.
fn unpack(data: &[u8], depth: u8, out: &mut VecDeque<Packet>) -> Option<()> {
    let (number, rest) = data.split_first_chunk::<4>()?;
    let number = u32::from_le_bytes(*number);
    if number & kind::PROTOBUF == 0 {
        // An old message without protobuf: none of those are for us.
        return Some(());
    }
    let number = number & !kind::PROTOBUF;
    let (size, rest) = rest.split_first_chunk::<4>()?;
    let (head, body) = rest.split_at_checked(u32::from_le_bytes(*size) as usize)?;
    if number != kind::MULTI {
        let head = Fields::read(head)?;
        out.push_back(Packet {
            kind: number,
            job: head.number(11).unwrap_or(u64::MAX),
            steamid: head.number(1).unwrap_or(0),
            session: head.number(2).unwrap_or(0),
            body: body.to_vec(),
        });
        return Some(());
    }
    if depth > 2 {
        return None;
    }
    let body = Fields::read(body)?;
    let packed = body.bytes(2).unwrap_or_default();
    let unzipped;
    let mut messages = if body.number(1).unwrap_or(0) > 0 {
        let mut plain = Vec::new();
        flate2::read::GzDecoder::new(packed)
            .take(LARGEST as u64 + 1)
            .read_to_end(&mut plain)
            .ok()?;
        if plain.len() > LARGEST {
            return None;
        }
        unzipped = plain;
        &unzipped[..]
    } else {
        packed
    };
    while !messages.is_empty() {
        let (size, rest) = messages.split_first_chunk::<4>()?;
        let (message, rest) = rest.split_at_checked(u32::from_le_bytes(*size) as usize)?;
        unpack(message, depth + 1, out)?;
        messages = rest;
    }
    Some(())
}

/// What changed since a change number.
#[derive(Debug, Default, PartialEq)]
pub struct Changes {
    /// The newest change number.
    pub now: u32,
    /// Steam does not know any more what changed since then: any app may
    /// have. It remembers about 7,000 changes, three to four hours.
    pub any_app: bool,
    /// The same for packages: about 20,000 changes.
    pub any_package: bool,
    /// The changed apps, each with its newest change number.
    pub apps: BTreeMap<u32, u32>,
    pub packages: BTreeMap<u32, u32>,
}

pub struct Steam<S = reqwest::Upgraded> {
    socket: Socket<S>,
    /// Came in a packed message and were not looked at yet.
    waiting: VecDeque<Packet>,
    steamid: u64,
    session: u64,
    jobs: u64,
    heartbeat: Duration,
    next_heartbeat: Instant,
}

impl Steam {
    /// Signs in at one of the servers Steam names.
    pub async fn connect(cancel: &CancellationToken) -> Result<Self, String> {
        let mut problem = "Steam names no connection server".to_string();
        for server in servers(cancel).await?.iter().take(TRIES) {
            let steam = async {
                let stream = crate::http::websocket(&format!("https://{server}/cmsocket/"))
                    .await
                    .map_err(|e| e.to_string())?;
                Steam::sign_in(stream).await
            };
            match tokio::time::timeout(SIGN_IN_TIMEOUT, steam).await {
                Ok(Ok(steam)) => return Ok(steam),
                Ok(Err(error)) => problem = format!("{server}: {error}"),
                Err(_) => problem = format!("{server}: no answer within 20 s"),
            }
        }
        Err(problem)
    }
}

async fn servers(cancel: &CancellationToken) -> Result<Vec<String>, String> {
    let answer = crate::http::get(crate::http::Get {
        url: SERVERS,
        headers: Vec::new(),
        cancel,
        timeout_ms: Some(20_000),
        first: None,
    })
    .await
    .map_err(|e| format!("Steam's list of connection servers: {e}"))?;
    let list: serde_json::Value = serde_json::from_str(&answer.body)
        .map_err(|e| format!("Steam's list of connection servers: {e}"))?;
    Ok(server_names(&list))
}

/// The servers at port 443 first: a firewall may keep the others away.
fn server_names(list: &serde_json::Value) -> Vec<String> {
    let mut names: Vec<String> = list["response"]["serverlist"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|server| server["endpoint"].as_str())
        .filter(|name| {
            name.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':'))
        })
        .map(str::to_string)
        .collect();
    names.sort_by_key(|name| !name.ends_with(":443"));
    names
}

impl<S: AsyncRead + AsyncWrite + Unpin> Steam<S> {
    /// Signs in anonymously on an open connection.
    async fn sign_in(stream: S) -> Result<Self, String> {
        let mut steam = Self {
            socket: Socket::new(stream),
            waiting: VecDeque::new(),
            steamid: ANONYMOUS,
            session: 0,
            jobs: 0,
            heartbeat: Duration::from_secs(9),
            next_heartbeat: Instant::now() + SIGN_IN_TIMEOUT * 2,
        };
        let hello = Message::default().number(1, PROTOCOL);
        steam.send(kind::HELLO, None, &hello).await?;
        let sign_in = Message::default()
            .number(1, PROTOCOL)
            .number(3, 0)
            .bytes(6, b"english")
            .number(7, LINUX);
        steam.send(kind::SIGN_IN, None, &sign_in).await?;
        let answer = loop {
            let packet = steam.next().await?;
            if packet.kind == kind::SIGNED_IN {
                break packet;
            }
        };
        let body = Fields::read(&answer.body).ok_or_else(damaged)?;
        let result = body.number(1).unwrap_or(2);
        if result != OK {
            return Err(format!("Steam refused the sign-in (result {result})"));
        }
        steam.steamid = answer.steamid;
        steam.session = answer.session;
        let seconds = body.number(3).unwrap_or(9).clamp(3, 60);
        steam.heartbeat = Duration::from_secs(seconds);
        steam.next_heartbeat = Instant::now() + steam.heartbeat;
        Ok(steam)
    }

    async fn send(&mut self, number: u32, job: Option<u64>, body: &Message) -> Result<(), String> {
        let mut head = Message::default()
            .fixed(1, self.steamid)
            .number(2, self.session);
        if let Some(job) = job {
            head = head.fixed(10, job);
        }
        let mut message = Vec::with_capacity(8 + head.0.len() + body.0.len());
        message.extend_from_slice(&(number | kind::PROTOBUF).to_le_bytes());
        message.extend_from_slice(&(head.0.len() as u32).to_le_bytes());
        message.extend_from_slice(&head.0);
        message.extend_from_slice(&body.0);
        self.socket.queue(2, &message);
        self.socket.flush().await.map_err(|e| e.to_string())
    }

    /// Steam's next message. Tells Steam every few seconds that this side is
    /// still there, or it hangs up.
    async fn next(&mut self) -> Result<Packet, String> {
        loop {
            if let Some(packet) = self.waiting.pop_front() {
                if packet.kind == kind::SIGNED_OUT {
                    let why = Fields::read(&packet.body).and_then(|body| body.number(1));
                    return Err(format!("Steam signed us out (result {})", why.unwrap_or(2)));
                }
                return Ok(packet);
            }
            tokio::select! {
                message = self.socket.receive() => {
                    let message = message.map_err(|e| e.to_string())?;
                    unpack(&message, 0, &mut self.waiting).ok_or_else(damaged)?;
                }
                () = tokio::time::sleep_until(self.next_heartbeat) => {
                    self.next_heartbeat = Instant::now() + self.heartbeat;
                    self.send(kind::HEARTBEAT, None, &Message::default()).await?;
                }
            }
        }
    }

    /// Keeps the connection for this long.
    pub async fn rest(&mut self, time: Duration) -> Result<(), String> {
        let until = Instant::now() + time;
        loop {
            match tokio::time::timeout_at(until, self.next()).await {
                Ok(Ok(_)) => {}
                Ok(Err(error)) => return Err(error),
                Err(_) => return Ok(()),
            }
        }
    }

    /// The answer to a question, in as many parts as Steam sends it.
    async fn ask(&mut self, question: u32, body: &Message) -> Result<Vec<Vec<u8>>, String> {
        self.jobs += 1;
        let job = self.jobs;
        let answer = async {
            self.send(question, Some(job), body).await?;
            let mut parts = Vec::new();
            loop {
                let packet = self.next().await?;
                if packet.job != job {
                    continue;
                }
                if packet.kind == kind::JOB_FAILED {
                    return Err("Steam could not answer".to_string());
                }
                if packet.kind != question + 1 {
                    continue;
                }
                let more = question == kind::INFO
                    && Fields::read(&packet.body).is_some_and(|b| b.number(6) == Some(1));
                parts.push(packet.body);
                if !more {
                    return Ok(parts);
                }
            }
        };
        tokio::time::timeout(ANSWER_TIMEOUT, answer)
            .await
            .unwrap_or_else(|_| Err("Steam did not answer within 20 s".into()))
    }

    /// What changed since change number `since`; since 0: nothing but the
    /// newest number.
    pub async fn changes(&mut self, since: u32, packages: bool) -> Result<Changes, String> {
        let question = Message::default()
            .number(1, since.into())
            .number(2, 1)
            .number(3, packages.into());
        let mut out = Changes::default();
        for part in self.ask(kind::CHANGES, &question).await? {
            let body = Fields::read(&part).ok_or_else(damaged)?;
            let yes = |field| body.number(field) == Some(1);
            out.now = body.id(1);
            out.any_app = yes(3) || yes(6);
            out.any_package = yes(3) || yes(7);
            for (field, list) in [(5, &mut out.apps), (4, &mut out.packages)] {
                for change in body.parts(field) {
                    let change = Fields::read(change).ok_or_else(damaged)?;
                    list.insert(change.id(1), change.id(2));
                }
            }
        }
        Ok(out)
    }
}

fn damaged() -> String {
    "Steam's answer is damaged".into()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tokio::io::DuplexStream;

    /// A stand-in for one of Steam's servers, at the other end of `duplex`.
    pub(crate) struct Server {
        stream: DuplexStream,
        input: BytesMut,
    }

    /// What the client sent.
    struct Asked {
        kind: u32,
        head: Vec<u8>,
        body: Vec<u8>,
    }

    impl Asked {
        fn job(&self) -> u64 {
            Fields::read(&self.head).unwrap().number(10).unwrap()
        }
    }

    const PLAYER: u64 = 0x01a0_0000_0012_3456;

    impl Server {
        fn start() -> (Self, DuplexStream) {
            let (stream, client) = tokio::io::duplex(1 << 16);
            let input = BytesMut::new();
            (Self { stream, input }, client)
        }

        /// The client's next frame, unmasked.
        async fn frame(&mut self) -> (u8, Vec<u8>) {
            loop {
                if let [first, second, ..] = self.input[..] {
                    assert_eq!(first & 0xf0, 0x80, "whole, no extension");
                    assert_eq!(second & 0x80, 0x80, "a client's frames are masked");
                    let (head, size) = match second & 0x7f {
                        126 if self.input.len() >= 4 => {
                            let size = [self.input[2], self.input[3]];
                            (4, usize::from(u16::from_be_bytes(size)))
                        }
                        126 => (4, usize::MAX / 2),
                        127 => panic!("no question is that long"),
                        size => (2, usize::from(size)),
                    };
                    if self.input.len() >= head + 4 + size {
                        self.input.advance(head);
                        let mask = self.input.split_to(4);
                        let content = self.input.split_to(size);
                        let content = content.iter().zip(mask.iter().cycle());
                        return (first & 0x0f, content.map(|(b, m)| b ^ m).collect());
                    }
                }
                let got = self.stream.read_buf(&mut self.input).await.unwrap();
                assert!(got > 0, "the client hung up");
            }
        }

        async fn asked(&mut self) -> Asked {
            let (kind, message) = self.frame().await;
            assert_eq!(kind, 2);
            let number = u32::from_le_bytes(message[..4].try_into().unwrap());
            let size = u32::from_le_bytes(message[4..8].try_into().unwrap()) as usize;
            Asked {
                kind: number & !kind::PROTOBUF,
                head: message[8..8 + size].to_vec(),
                body: message[8 + size..].to_vec(),
            }
        }

        async fn write(&mut self, bytes: &[u8]) {
            self.stream.write_all(bytes).await.unwrap();
        }

        async fn say(&mut self, message: &[u8]) {
            self.write(&server_frame(true, 2, message)).await;
        }

        /// Answers the client's sign-in.
        async fn sign_in(&mut self, result: u64) {
            let hello = self.asked().await;
            assert_eq!(hello.kind, kind::HELLO);
            let sign_in = self.asked().await;
            assert_eq!(sign_in.kind, kind::SIGN_IN);
            let head = Fields::read(&sign_in.head).unwrap();
            assert_eq!(head.number(1), Some(ANONYMOUS));
            let body = Fields::read(&sign_in.body).unwrap();
            assert_eq!(body.number(1), Some(PROTOCOL));
            assert_eq!(body.bytes(6), Some(&b"english"[..]));
            // Steam's "enum number" before protobuf: skipped.
            self.say(&5501u32.to_le_bytes()).await;
            let answer = Message::default().number(1, result).number(3, 9);
            let head = Message::default().fixed(1, PLAYER).number(2, 77);
            self.say(&steam(kind::SIGNED_IN, head, &answer)).await;
        }
    }

    fn server_frame(last: bool, kind: u8, content: &[u8]) -> Vec<u8> {
        let mut out = vec![if last { 0x80 | kind } else { kind }];
        match content.len() {
            size @ 0..=125 => out.push(size as u8),
            size @ 126..=0xffff => {
                out.push(126);
                out.extend_from_slice(&(size as u16).to_be_bytes());
            }
            size => {
                out.push(127);
                out.extend_from_slice(&(size as u64).to_be_bytes());
            }
        }
        out.extend_from_slice(content);
        out
    }

    fn steam(number: u32, head: Message, body: &Message) -> Vec<u8> {
        let mut out = (number | kind::PROTOBUF).to_le_bytes().to_vec();
        out.extend_from_slice(&(head.0.len() as u32).to_le_bytes());
        out.extend_from_slice(&head.0);
        out.extend_from_slice(&body.0);
        out
    }

    fn answer(asked: &Asked, body: &Message) -> Vec<u8> {
        let head = Message::default().fixed(11, asked.job());
        steam(asked.kind + 1, head, body)
    }

    /// Several messages in one, as Steam likes to send them.
    fn packed(messages: &[Vec<u8>], gzip: bool) -> Vec<u8> {
        let mut plain = Vec::new();
        for message in messages {
            plain.extend_from_slice(&(message.len() as u32).to_le_bytes());
            plain.extend_from_slice(message);
        }
        let body = if gzip {
            use std::io::Write;
            let mut zip = flate2::write::GzEncoder::new(Vec::new(), Default::default());
            zip.write_all(&plain).unwrap();
            let zipped = zip.finish().unwrap();
            Message::default()
                .number(1, plain.len() as u64)
                .bytes(2, &zipped)
        } else {
            Message::default().bytes(2, &plain)
        };
        steam(kind::MULTI, Message::default(), &body)
    }

    async fn signed_in() -> (Server, Steam<DuplexStream>) {
        let (mut server, client) = Server::start();
        let (_, steam) = tokio::join!(server.sign_in(OK), Steam::sign_in(client));
        (server, steam.unwrap())
    }

    #[test]
    fn numbers_and_messages_are_read_back() {
        for n in [0, 1, 127, 128, 300, u64::from(u32::MAX), u64::MAX] {
            let message = Message::default()
                .number(3, n)
                .fixed(12, n)
                .bytes(200, b"x");
            let fields = Fields::read(&message.0).unwrap();
            assert_eq!(fields.number(3), Some(n));
            assert_eq!(fields.number(12), Some(n));
            assert_eq!(fields.bytes(200), Some(&b"x"[..]));
            assert_eq!(fields.number(200), None);
            assert_eq!(fields.bytes(4), None);
            // Cut anywhere: damaged or shorter, never a panic.
            for end in 0..message.0.len() {
                Fields::read(&message.0[..end]);
            }
        }
        assert!(Fields::read(&[0x0b]).is_none(), "groups are not used");
        assert!(Fields::read(&[0xff; 12]).is_none(), "a number without end");
    }

    #[test]
    fn frames_of_every_size() {
        for size in [0usize, 1, 125, 126, 0xffff, 0x10000] {
            let content = vec![7u8; size];
            let whole = server_frame(true, 2, &content);
            for cut in [1, 2, 3, 5, 9, whole.len().saturating_sub(1)] {
                if cut < whole.len() {
                    let mut input = BytesMut::from(&whole[..cut]);
                    assert!(frame(&mut input).unwrap().is_none(), "{size} {cut}");
                }
            }
            let mut input = BytesMut::from(&whole[..]);
            input.extend_from_slice(b"next");
            let (last, kind, got) = frame(&mut input).unwrap().unwrap();
            assert!(last && kind == 2 && got[..] == content[..], "{size}");
            assert_eq!(&input[..], b"next");
        }
        let huge = [0x82, 127, 0xff, 0, 0, 0, 0, 0, 0, 0];
        assert!(frame(&mut BytesMut::from(&huge[..])).is_err());
        assert!(
            frame(&mut BytesMut::from(&[0x82, 0x80, 0, 0][..])).is_err(),
            "masked"
        );
    }

    #[test]
    fn servers_at_the_usual_port_first() {
        let list = serde_json::json!({ "response": { "serverlist": [
            { "endpoint": "cmp2-lax1.steamserver.net:27018", "type": "websockets" },
            { "endpoint": "cmp2-lax1.steamserver.net:443" },
            { "endpoint": "bad/host:443" },
            { "legacy_endpoint": "x" },
            { "endpoint": "cmp1-lax1.steamserver.net:443" },
        ] } });
        assert_eq!(
            server_names(&list),
            [
                "cmp2-lax1.steamserver.net:443",
                "cmp1-lax1.steamserver.net:443",
                "cmp2-lax1.steamserver.net:27018"
            ]
        );
        assert!(server_names(&serde_json::Value::Null).is_empty());
    }

    #[tokio::test]
    async fn a_refused_sign_in_says_why() {
        let (mut server, client) = Server::start();
        let (_, steam) = tokio::join!(server.sign_in(84), Steam::sign_in(client));
        assert_eq!(
            steam.err().unwrap(),
            "Steam refused the sign-in (result 84)"
        );
    }

    #[tokio::test]
    async fn changes_in_a_packed_answer_with_a_ping_and_in_pieces() {
        let (mut server, mut steam) = signed_in().await;
        let serve = async {
            let asked = server.asked().await;
            assert_eq!(asked.kind, kind::CHANGES);
            let head = Fields::read(&asked.head).unwrap();
            assert_eq!(head.number(1), Some(PLAYER), "who Steam says we are");
            assert_eq!(head.number(2), Some(77));
            let body = Fields::read(&asked.body).unwrap();
            assert_eq!(body.number(1), Some(42));
            assert_eq!((body.number(2), body.number(3)), (Some(1), Some(1)));
            let change = |id, number| Message::default().number(1, id).number(2, number).0;
            let changes = Message::default()
                .number(1, 50)
                .number(2, 42)
                .bytes(5, &change(730, 48))
                .bytes(5, &change(570, 50))
                .bytes(4, &change(12, 49));
            let message = packed(
                &[
                    steam_message(9999),
                    packed(&[answer(&asked, &changes)], false),
                ],
                true,
            );
            let (first, second) = message.split_at(20);
            server.write(&server_frame(false, 2, first)).await;
            server.write(&server_frame(true, 9, b"there?")).await;
            server.write(&server_frame(true, 0, second)).await;
            assert_eq!(server.frame().await, (10, b"there?".to_vec()));
        };
        let (changes, ()) = tokio::join!(steam.changes(42, true), async {
            serve.await;
        });
        let changes = changes.unwrap();
        assert_eq!(changes.now, 50);
        assert_eq!(changes.apps, BTreeMap::from([(570, 50), (730, 48)]));
        assert_eq!(changes.packages, BTreeMap::from([(12, 49)]));
        assert!(!changes.any_app && !changes.any_package);
    }

    fn steam_message(kind: u32) -> Vec<u8> {
        steam(kind, Message::default(), &Message::default())
    }

    #[tokio::test]
    async fn too_long_ago_for_steam() {
        let (mut server, mut steam) = signed_in().await;
        let serve = async {
            let asked = server.asked().await;
            let body = Message::default().number(1, 9000).number(6, 1);
            server.say(&answer(&asked, &body)).await;
            let asked = server.asked().await;
            let body = Message::default().number(1, 9000).number(3, 1);
            server.say(&answer(&asked, &body)).await;
        };
        let ask = async {
            let apps = steam.changes(1, false).await.unwrap();
            assert!(apps.any_app && !apps.any_package);
            let all = steam.changes(1, false).await.unwrap();
            assert!(all.any_app && all.any_package);
        };
        tokio::join!(serve, ask);
    }

    #[tokio::test]
    async fn the_end_of_a_connection_has_a_reason() {
        let (mut server, mut steam) = signed_in().await;
        let (error, ()) = tokio::join!(steam.changes(1, false), async {
            let asked = server.asked().await;
            let head = Message::default().fixed(11, asked.job());
            let failed = super::tests::steam(kind::JOB_FAILED, head, &Message::default());
            server.say(&failed).await;
        });
        assert_eq!(error.unwrap_err(), "Steam could not answer");

        let (error, ()) = tokio::join!(steam.changes(1, false), async {
            server.asked().await;
            let why = Message::default().number(1, 6);
            let out = super::tests::steam(kind::SIGNED_OUT, Message::default(), &why);
            server.say(&out).await;
        });
        assert_eq!(error.unwrap_err(), "Steam signed us out (result 6)");

        let (error, ()) = tokio::join!(steam.rest(Duration::from_secs(5)), async {
            server.write(&server_frame(true, 8, &[3, 232])).await;
        });
        assert_eq!(error.unwrap_err(), "Steam ended the connection");

        let (mut server, mut steam) = signed_in().await;
        let (error, ()) = tokio::join!(steam.changes(1, false), async {
            let asked = server.asked().await;
            let mut damaged = answer(&asked, &Message::default().bytes(5, b"xyz"));
            damaged.truncate(damaged.len() - 1);
            server.say(&damaged).await;
        });
        assert_eq!(error.unwrap_err(), "Steam's answer is damaged");

        drop(server);
        let error = steam.changes(1, false).await.unwrap_err();
        assert!(error.contains("broke") || error.contains("pipe"), "{error}");
    }

    #[tokio::test]
    async fn says_it_is_there_and_loses_nothing_while_waiting() {
        let (mut server, mut steam) = signed_in().await;
        steam.heartbeat = Duration::from_millis(30);
        steam.next_heartbeat = Instant::now() + steam.heartbeat;
        let whole = server_frame(true, 2, &steam_message(9999));
        let (start, end) = whole.split_at(5);
        // Half a message, then nothing: the wait ends all the same.
        server.write(start).await;
        steam.rest(Duration::from_millis(100)).await.unwrap();
        let mut beats = 0;
        while let Ok(asked) = tokio::time::timeout(Duration::from_millis(5), server.asked()).await {
            assert_eq!(asked.kind, kind::HEARTBEAT);
            beats += 1;
        }
        assert!((2..=4).contains(&beats), "{beats}");
        // Its other half comes with the next answer.
        steam.next_heartbeat = Instant::now() + Duration::from_secs(60);
        let (changes, ()) = tokio::join!(steam.changes(1, false), async {
            let asked = server.asked().await;
            server.write(end).await;
            let body = Message::default().number(1, 3);
            server.say(&answer(&asked, &body)).await;
        });
        assert_eq!(changes.unwrap().now, 3);
    }

    /// Asks Steam itself: `cargo test -- --ignored --nocapture asks_steam`.
    /// `HTTPS_PROXY` is used when it is set.
    #[tokio::test]
    #[ignore = "needs the network"]
    async fn asks_steam() {
        crate::http::net().configure(
            &Default::default(),
            std::env::var("HTTPS_PROXY").ok(),
            false,
        );
        let started = Instant::now();
        let mut steam = Steam::connect(&CancellationToken::new()).await.unwrap();
        crate::out!("signed in after {:?}", started.elapsed());
        let now = steam.changes(0, false).await.unwrap().now;
        let changes = steam.changes(now - 1000, true).await.unwrap();
        crate::out!(
            "change {now}; the last 1000: {} apps, {} packages",
            changes.apps.len(),
            changes.packages.len()
        );
        steam.rest(Duration::from_secs(20)).await.unwrap();
        crate::out!(
            "still signed in: {}",
            steam.changes(0, false).await.unwrap().now
        );
    }
}
