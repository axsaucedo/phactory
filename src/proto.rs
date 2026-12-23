// Wire format (protocol.md section 2): 1 byte type | 4 bytes length, big-endian | payload.
// Requests and replies are JSON in J frames; streams add O, E and R frames.
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

pub const MAX_FRAME: usize = 16 << 20;

/// The protocol a ph binary speaks. A client and a daemon that disagree
/// refuse to talk (except kill-server), so an old daemon left running after
/// an upgrade says so instead of misbehaving. Change it whenever requests,
/// replies or frames change meaning. Daemons from before it say nothing,
/// which reads as 1.
pub const PROTO: u32 = 3;

/// Requests that every build takes from every other, or an old daemon could not
/// be stopped or reloaded. What they mean never changes.
pub fn any_version(op: &str) -> bool {
    matches!(op, "kill-server" | "reload")
}

/// What `ph wait` is told when the daemon hands over to a new build while it
/// waits. It asks again.
pub const RELOADED: &str = "ph was reloaded meanwhile: ask again";

/// Why a client and a daemon of different builds will not talk.
pub fn mismatch(daemon: u32) -> String {
    format!("the running ph daemon is from another build (protocol {daemon}, this ph speaks {PROTO}). `ph reload` puts this one in its place and keeps everything running, if the two get along. Else stop it with `ph kill-server` (forgets the layout), or with `pkill -TERM -f \"ph daemon\"` to keep the layout for the next start, then run ph again.")
}

pub fn frame(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(payload.len() + 5);
    v.push(kind);
    v.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    v.extend_from_slice(payload);
    v
}

pub enum ReadErr {
    /// The peer closed, timed out or the socket failed: just close.
    Gone,
    /// Something we can answer with an error reply before closing.
    Bad(String),
}

/// Read one frame, giving up at `deadline`. The payload buffer grows only as
/// bytes arrive, so a header claiming 4 GiB costs nothing until they do.
pub fn read_frame(s: &mut UnixStream, deadline: Instant) -> Result<(u8, Vec<u8>), ReadErr> {
    let mut head = [0u8; 5];
    read_full(s, &mut head, deadline)?;
    let kind = head[0];
    let n = u32::from_be_bytes([head[1], head[2], head[3], head[4]]) as usize;
    if n > MAX_FRAME {
        return Err(ReadErr::Bad(format!("frame of {n} bytes is over the 16 MiB limit")));
    }
    let mut buf = Vec::new();
    while buf.len() < n {
        let at = buf.len();
        buf.resize(n.min(at + (64 << 10)), 0);
        read_full(s, &mut buf[at..], deadline)?;
    }
    Ok((kind, buf))
}

fn read_full(s: &mut UnixStream, mut b: &mut [u8], deadline: Instant) -> Result<(), ReadErr> {
    while !b.is_empty() {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ReadErr::Gone);
        }
        // A deadline days away means none (an attached client may be quiet for days).
        let t = if left > Duration::from_secs(86400) { None } else { Some(left.max(Duration::from_millis(1))) };
        s.set_read_timeout(t).map_err(|_| ReadErr::Gone)?;
        match s.read(b) {
            Ok(0) => return Err(ReadErr::Gone),
            Ok(n) => b = &mut b[n..],
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return Err(ReadErr::Gone),
        }
    }
    Ok(())
}

pub fn write_json(s: &mut UnixStream, v: &impl Serialize) -> io::Result<()> {
    let b = serde_json::to_vec(v).map_err(io::Error::other)?;
    s.write_all(&frame(b'J', &b))
}

/// Base64 in JSON, as protocol.md section 3 says.
pub mod b64 {
    use super::*;
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&base64::engine::general_purpose::STANDARD.encode(v))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let s: Option<String> = Option::deserialize(d)?;
        match s {
            None => Ok(Vec::new()),
            Some(s) => base64::engine::general_purpose::STANDARD.decode(s.as_bytes()).map_err(serde::de::Error::custom),
        }
    }
}

/// A moment as its distance from now in microseconds, for what one build hands
/// to the next (core/reload.rs): an Instant means nothing outside its process.
pub mod clock {
    use super::*;
    use serde::{Deserializer, Serializer};

    fn from_now(t: &Instant) -> i64 {
        let now = Instant::now();
        if *t > now { (*t - now).as_micros() as i64 } else { -((now - *t).as_micros() as i64) }
    }

    fn at(us: i64) -> Instant {
        let (now, d) = (Instant::now(), Duration::from_micros(us.unsigned_abs()));
        if us > 0 { now + d } else { now.checked_sub(d).unwrap_or(now) }
    }

    pub fn serialize<S: Serializer>(t: &Instant, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_i64(from_now(t))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Instant, D::Error> {
        i64::deserialize(d).map(at)
    }

    pub mod opt {
        use super::*;

        pub fn serialize<S: Serializer>(t: &Option<Instant>, s: S) -> Result<S::Ok, S::Error> {
            t.as_ref().map(from_now).serialize(s)
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Instant>, D::Error> {
            Option::<i64>::deserialize(d).map(|t| t.map(at))
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Req {
    pub op: String,
    pub pane: String,
    pub name: String,
    pub argv: Vec<String>,
    pub cwd: String,
    #[serde(with = "b64")]
    pub data: Vec<u8>,
    pub cols: i64,
    pub rows: i64,
    pub a: i64,
    pub b: i64,
    pub history: bool,
    pub tab: i64,
    pub to: i64,
    pub dir: String,
    pub ascii: bool,
    /// `ui`: the client's terminal has kitty keys.
    pub kitty: bool,
    pub state: String,
    pub timeout_ms: i64,
    /// `popup`: its size and place, in percent (`80x60`), and its title.
    pub size: String,
    pub at: String,
    pub title: String,
    /// The pane a command came from (its PH_PANE), empty for the owner.
    pub from: String,
    /// `wait`: text that ends the wait once it is on the pane's screen.
    pub text: String,
    /// `newtab`, `split`: the key of a temporary pane (temp.rs), and the pane
    /// it was started from.
    pub temporary: String,
    pub parent: String,
    /// The client's protocol (PROTO); 0 from clients that do not say.
    pub v: u32,
    /// `ui`: the client's terminal is Ghostty and runs our shader.
    pub shader: bool,
    /// `ui`: it is Ghostty, but with the shader of another ph.
    pub other_shader: bool,
    /// `ui`: it is Ghostty, which shows pictures in place of characters (marks.rs).
    pub pictures: bool,
    /// `ui`: the client's terminal device, if that terminal is Ghostty: by it
    /// a click on a notification finds the window.
    pub tty: String,
    /// `ui`: what the status line shows first: a word and what it is about.
    pub hint: Option<(String, String)>,
    /// `ui-size` of a client: a cell in pixels, 0 if not known.
    pub cell_w: u32,
    pub cell_h: u32,
    /// `ui`: what the client's own terminal said about itself on attach.
    pub facts: Option<Facts>,
}

/// The owner's terminal's colours (`rrggbb`, empty if it did not say) and
/// cell size in pixels, asked once by the client on attach, so the daemon
/// can answer programs that ask the same questions.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    pub fg: String,
    pub bg: String,
    pub cursor: String,
    /// Colours 0 to 15 of the palette.
    pub palette: Vec<String>,
    pub cell_w: u32,
    pub cell_h: u32,
}

impl Facts {
    pub fn is_empty(&self) -> bool {
        *self == Facts::default()
    }
}

#[derive(Debug, Default, Serialize)]
pub struct Reply {
    pub ok: bool,
    /// The daemon's protocol, set on every reply as it is sent.
    pub v: u32,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub err: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub id: u32,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "Vec::is_empty", with = "b64")]
    pub data: Vec<u8>,
}

fn is_zero(v: &u32) -> bool {
    *v == 0
}

impl Reply {
    pub fn ok() -> Self {
        Reply { ok: true, ..Default::default() }
    }
    pub fn err(e: impl Into<String>) -> Self {
        Reply { err: e.into(), ..Default::default() }
    }
    pub fn text(t: String) -> Self {
        Reply { ok: true, text: t, ..Default::default() }
    }
}
