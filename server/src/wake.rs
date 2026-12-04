//! the stand-in that answers on a sleeping server's port.
//!
//! just enough of the minecraft protocol to be polite, and stable since 1.7:
//! the handshake (which says whether the client wants the server list status
//! or to log in), the status reply and its ping, and the login disconnect.
//! the server list shows "Sleeping, join to wake it"; a login wakes it. for a
//! pack that wakes within the hold limit the stand-in holds the player's
//! connection and passes it through once the server is up ("hold the door");
//! otherwise it disconnects them with a message to rejoin in a moment.
//!
//! a client drops a login that hears nothing for 30 s. clients from 1.13 on
//! answer a login plugin request ("do you speak this channel?") with "no", so
//! the stand-in asks one every few seconds while it holds the door, which
//! keeps them listening for as long as the pack takes to wake. older clients
//! get the silent 25 s.

use std::time::Duration;

use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::ping::{read_varint, write_varint};

/// minecraft drops a silent login after about 30 s, so a silent hold must finish sooner
pub const SILENT_HOLD_LIMIT: Duration = Duration::from_secs(25);
/// how long a client that answers keep-alive questions is held; a pack that takes longer to wake gets "rejoin in a moment"
pub const HOLD_LIMIT: Duration = Duration::from_secs(75);
/// the first protocol with login plugin requests (1.13)
const PLUGIN_REQUEST_PROTOCOL: i32 = 393;
/// how often a held client is asked something, well inside its 30 s silence limit
pub const KEEP_ALIVE_EVERY: Duration = Duration::from_secs(8);
/// the channel the keep-alive question asks about; no mod speaks it, so every client says "no"
const KEEP_ALIVE_CHANNEL: &str = "fadedcraft:waking";
const MAX_PACKET: usize = 4096;

#[derive(Debug, PartialEq)]
pub struct Handshake {
    pub protocol: i32,
    /// 1 status (the server list), 2 login, 3 transfer (treated as login)
    pub next_state: i32,
}

/// what a stand-in needs to know about the server it covers
#[derive(Clone)]
pub struct Sleeper {
    pub server_id: String,
    pub name: String,
    pub port: u16,
    pub max_players: u32,
    /// how long its last wake took, from container start to "Done"; None when never measured
    pub wake_seconds: Option<f64>,
}

/// whether this client answers login plugin requests, so it can be kept talking while held
pub fn answers_keep_alive(protocol: i32) -> bool {
    protocol >= PLUGIN_REQUEST_PROTOCOL
}

/// how long this client can be held at the door
pub fn hold_limit(protocol: i32) -> Duration {
    if answers_keep_alive(protocol) { HOLD_LIMIT } else { SILENT_HOLD_LIMIT }
}

/// whether a pack that wakes in `wake_seconds` can hold this client until it is up
pub fn can_hold(wake_seconds: Option<f64>, protocol: i32) -> bool {
    wake_seconds.is_some_and(|seconds| seconds < hold_limit(protocol).as_secs_f64())
}

/// wrap an id and body as a length-prefixed packet
pub fn packet(id: i32, body: &[u8]) -> Vec<u8> {
    let mut inner = Vec::new();
    write_varint(&mut inner, id);
    inner.extend_from_slice(body);
    let mut framed = Vec::new();
    write_varint(&mut framed, inner.len() as i32);
    framed.extend_from_slice(&inner);
    framed
}

fn string_body(text: &str) -> Vec<u8> {
    let mut body = Vec::new();
    write_varint(&mut body, text.len() as i32);
    body.extend_from_slice(text.as_bytes());
    body
}

/// read a handshake packet's body (after its length and id)
pub fn parse_handshake(body: &[u8]) -> Option<Handshake> {
    let (protocol, used) = read_varint(body)?;
    let mut at = used;
    let (address_length, used) = read_varint(&body[at..])?;
    at += used + address_length as usize + 2; // the address, then a u16 port
    let (next_state, _) = read_varint(body.get(at..)?)?;
    Some(Handshake { protocol, next_state })
}

/// the server list entry: the client's own protocol echoed so it does not say "incompatible"
pub fn status_reply(sleeper: &Sleeper, protocol: i32) -> Vec<u8> {
    let about = |seconds: f64| (seconds / 10.0).ceil() as u64 * 10;
    let wake = match sleeper.wake_seconds {
        Some(seconds) if seconds < 15.0 => "join to wake it (a few seconds)".to_string(),
        Some(seconds) if can_hold(Some(seconds), protocol) => format!("join and wait about {} s", about(seconds)),
        Some(seconds) => format!("join to wake it, then rejoin in about {} s", about(seconds)),
        None => "join to wake it".to_string(),
    };
    let status = json!({
        "version": { "name": "sleeping", "protocol": protocol },
        "players": { "max": sleeper.max_players, "online": 0, "sample": [] },
        "description": { "text": format!("{} is sleeping, {wake}", sleeper.name) },
    });
    packet(0x00, &string_body(&status.to_string()))
}

/// a login plugin request about a channel nobody speaks; the client answers "not understood"
pub fn keep_alive_question(message_id: i32) -> Vec<u8> {
    let mut body = Vec::new();
    write_varint(&mut body, message_id);
    body.extend(string_body(KEEP_ALIVE_CHANNEL));
    packet(0x04, &body)
}

/// the login disconnect: a json text component, the same shape in every version's login state
pub fn disconnect(message: &str) -> Vec<u8> {
    packet(0x00, &string_body(&json!({ "text": message }).to_string()))
}

/// read one length-prefixed packet, returning its raw bytes (length included), its id and body
async fn read_packet(stream: &mut TcpStream) -> anyhow::Result<(Vec<u8>, i32, Vec<u8>)> {
    let mut raw = Vec::new();
    let length = loop {
        let mut byte = [0u8; 1];
        stream.read_exact(&mut byte).await?;
        raw.push(byte[0]);
        if let Some((length, _)) = read_varint(&raw) {
            break length as usize;
        }
        anyhow::ensure!(raw.len() < 5, "bad packet length");
    };
    anyhow::ensure!(length > 0 && length <= MAX_PACKET, "packet too large");
    let mut inner = vec![0u8; length];
    stream.read_exact(&mut inner).await?;
    raw.extend_from_slice(&inner);
    let (id, used) = read_varint(&inner).ok_or_else(|| anyhow::anyhow!("bad packet id"))?;
    Ok((raw, id, inner[used..].to_vec()))
}

/// what a connection to a sleeping server turned out to be
pub enum Visit {
    /// someone looked at the server list; nothing to do
    Looked,
    /// someone wants in: the bytes they already sent, for passing through when held
    Joining(Joiner),
}

/// a player waiting at a sleeping server's door
pub struct Joiner {
    pub stream: TcpStream,
    /// their handshake and login start, replayed to the real server
    pub sent: Vec<u8>,
    /// their protocol version, which decides how long they can be held
    pub protocol: i32,
}

/// answer one connection: a status exchange in full, or the start of a login
pub async fn greet(mut stream: TcpStream, sleeper: &Sleeper) -> anyhow::Result<Visit> {
    let (handshake_raw, id, body) = tokio::time::timeout(Duration::from_secs(5), read_packet(&mut stream)).await??;
    anyhow::ensure!(id == 0x00, "not a handshake");
    let handshake = parse_handshake(&body).ok_or_else(|| anyhow::anyhow!("unreadable handshake"))?;
    if handshake.next_state == 1 {
        // status request, then an optional ping whose payload is echoed back
        let _ = tokio::time::timeout(Duration::from_secs(5), read_packet(&mut stream)).await??;
        stream.write_all(&status_reply(sleeper, handshake.protocol)).await?;
        if let Ok(Ok((_, 0x01, payload))) = tokio::time::timeout(Duration::from_secs(5), read_packet(&mut stream)).await {
            stream.write_all(&packet(0x01, &payload)).await?;
        }
        return Ok(Visit::Looked);
    }
    // login start: keep it to replay to the real server if we hold the door
    let (login_raw, _, _) = tokio::time::timeout(Duration::from_secs(5), read_packet(&mut stream)).await??;
    let mut sent = handshake_raw;
    sent.extend_from_slice(&login_raw);
    Ok(Visit::Joining(Joiner { stream, sent, protocol: handshake.protocol }))
}

/// listen on the sleeping server's port until someone tries to join; returns their visit
pub async fn wait_for_a_join(sleeper: &Sleeper) -> anyhow::Result<Joiner> {
    let listener = TcpListener::bind(("0.0.0.0", sleeper.port)).await?;
    loop {
        let (stream, _) = listener.accept().await?;
        match greet(stream, sleeper).await {
            Ok(Visit::Joining(joiner)) => return Ok(joiner),
            Ok(Visit::Looked) => {}
            Err(error) => tracing::debug!(server = %sleeper.server_id, "stand-in: {error}"),
        }
    }
}

/// ask a held client the keep-alive question and read its "not understood";
/// asked and answered in turn, so no answer is left in flight to reach the real server
pub async fn keep_alive(client: &mut TcpStream, message_id: i32) -> anyhow::Result<()> {
    client.write_all(&keep_alive_question(message_id)).await?;
    let answer = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let (_, id, body) = read_packet(client).await?;
            // the login plugin response is 0x02 in every version that has it
            if id == 0x02 && read_varint(&body).map(|(answered, _)| answered) == Some(message_id) {
                return anyhow::Ok(());
            }
        }
    });
    answer.await.map_err(|_| anyhow::anyhow!("the client did not answer a keep-alive"))?
}

/// relay a held player to the now-running server, replaying what they already sent
pub async fn pass_through(mut client: TcpStream, sent: Vec<u8>, port: u16) -> anyhow::Result<()> {
    let mut upstream = TcpStream::connect(("127.0.0.1", port)).await?;
    upstream.write_all(&sent).await?;
    tokio::io::copy_bidirectional(&mut client, &mut upstream).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sleeper(wake_seconds: Option<f64>) -> Sleeper {
        Sleeper { server_id: "s1".into(), name: "Cozy Crops".into(), port: 25566, max_players: 20, wake_seconds }
    }

    /// a client's handshake as the wiki lays it out: protocol, address, port, next state
    fn client_handshake(protocol: i32, next_state: i32) -> Vec<u8> {
        let mut body = Vec::new();
        write_varint(&mut body, protocol);
        body.extend(string_body("100.64.0.15"));
        body.extend_from_slice(&25566u16.to_be_bytes());
        write_varint(&mut body, next_state);
        body
    }

    #[test]
    fn a_handshake_says_which_version_and_whether_it_is_a_login() {
        assert_eq!(parse_handshake(&client_handshake(767, 1)), Some(Handshake { protocol: 767, next_state: 1 }));
        assert_eq!(parse_handshake(&client_handshake(340, 2)), Some(Handshake { protocol: 340, next_state: 2 }), "1.12.2");
        assert_eq!(parse_handshake(&[0x80]), None);
    }

    #[test]
    fn the_server_list_says_sleeping_with_the_clients_own_version() {
        let reply = status_reply(&sleeper(Some(41.0)), 767);
        let (length, used) = read_varint(&reply).unwrap();
        assert_eq!(length as usize, reply.len() - used);
        assert_eq!(reply[used], 0x00);
        let (text_length, text_used) = read_varint(&reply[used + 1..]).unwrap();
        let text = std::str::from_utf8(&reply[used + 1 + text_used..]).unwrap();
        assert_eq!(text.len(), text_length as usize);
        let status: serde_json::Value = serde_json::from_str(text).unwrap();
        assert_eq!(status["version"]["protocol"], 767);
        assert_eq!(status["description"]["text"], "Cozy Crops is sleeping, join and wait about 50 s");
        assert_eq!(status["players"]["online"], 0);
    }

    #[test]
    fn a_fast_pack_promises_seconds_and_the_kick_is_a_json_text() {
        let reply = status_reply(&sleeper(Some(8.0)), 767);
        assert!(String::from_utf8_lossy(&reply).contains("a few seconds"));
        let slow = status_reply(&sleeper(Some(120.0)), 767);
        assert!(String::from_utf8_lossy(&slow).contains("then rejoin in about 120 s"));
        let old_client = status_reply(&sleeper(Some(41.0)), 340);
        assert!(String::from_utf8_lossy(&old_client).contains("then rejoin in about 50 s"), "1.12 cannot be kept talking");
        let kick = disconnect("Waking up, rejoin in a minute");
        assert!(String::from_utf8_lossy(&kick).ends_with(r#"{"text":"Waking up, rejoin in a minute"}"#));
    }

    #[tokio::test]
    async fn a_real_socket_gets_a_status_then_a_login_is_caught_with_its_bytes() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let the_sleeper = Sleeper { port, ..sleeper(Some(5.0)) };
        let server = tokio::spawn(async move {
            let mut visits = Vec::new();
            for _ in 0..2 {
                let (stream, _) = listener.accept().await.unwrap();
                visits.push(match greet(stream, &the_sleeper).await.unwrap() {
                    Visit::Looked => "looked".to_string(),
                    Visit::Joining(joiner) => format!("joining with {} bytes", joiner.sent.len()),
                });
            }
            visits
        });
        // a server list refresh: handshake(status), status request, ping
        let mut list = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        list.write_all(&packet(0x00, &client_handshake(767, 1))).await.unwrap();
        list.write_all(&packet(0x00, &[])).await.unwrap();
        let mut reply = vec![0u8; 512];
        let read = list.read(&mut reply).await.unwrap();
        assert!(String::from_utf8_lossy(&reply[..read]).contains("is sleeping"));
        list.write_all(&packet(0x01, &42i64.to_be_bytes())).await.unwrap();
        let mut pong = vec![0u8; 16];
        let read = list.read(&mut pong).await.unwrap();
        assert_eq!(&pong[..read], &packet(0x01, &42i64.to_be_bytes())[..]);
        // a join: handshake(login), login start with a name
        let mut join = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let handshake = packet(0x00, &client_handshake(767, 2));
        let login = packet(0x00, &string_body("fadedlamp"));
        join.write_all(&handshake).await.unwrap();
        join.write_all(&login).await.unwrap();
        let visits = server.await.unwrap();
        assert_eq!(visits, vec!["looked".to_string(), format!("joining with {} bytes", handshake.len() + login.len())]);
    }

    #[test]
    fn new_clients_are_held_longer_than_the_silent_limit() {
        assert!(can_hold(Some(44.0), 763), "1.20.1 waits through a 44 s wake");
        assert!(!can_hold(Some(44.0), 340), "1.12.2 would time out");
        assert!(can_hold(Some(20.0), 340));
        assert!(!can_hold(Some(90.0), 767));
        assert!(!can_hold(None, 767), "never measured: not promised");
    }

    #[tokio::test]
    async fn a_held_client_is_kept_talking_and_its_answer_never_reaches_the_server() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        // a client: reads the question, answers "not understood" for the same id
        let client = tokio::spawn(async move {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            let (_, id, body) = read_packet(&mut stream).await.unwrap();
            assert_eq!(id, 0x04);
            let (message_id, used) = read_varint(&body).unwrap();
            let (length, more) = read_varint(&body[used..]).unwrap();
            assert_eq!(&body[used + more..used + more + length as usize], KEEP_ALIVE_CHANNEL.as_bytes());
            let mut answer = Vec::new();
            write_varint(&mut answer, message_id);
            answer.push(0); // not understood
            stream.write_all(&packet(0x02, &answer)).await.unwrap();
            stream
        });
        let (mut held, _) = listener.accept().await.unwrap();
        keep_alive(&mut held, 7).await.unwrap();
        // nothing is left unread on the client's side of the stand-in
        let mut client = client.await.unwrap();
        client.write_all(b"x").await.unwrap();
        let mut next = [0u8; 1];
        held.read_exact(&mut next).await.unwrap();
        assert_eq!(&next, b"x");
    }
}
