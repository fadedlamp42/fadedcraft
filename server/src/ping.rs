//! the minecraft server list ping: what a client's multiplayer screen asks
//! a server, spoken over a raw tcp socket. a server that answers it is
//! accepting players, which is a stronger claim than "the port is open".
//!
//! protocol: https://minecraft.wiki/w/Java_Edition_protocol/Server_List_Ping

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

const PROTOCOL_ANY: i32 = -1;
const STEP_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PingResult {
    pub version_name: String,
    pub protocol: i64,
    pub players_online: i64,
    pub players_max: i64,
    pub motd: String,
    pub latency_ms: u64,
    /// mods the server advertises (forge/neoforge list them; fabric usually does not)
    pub advertised_mods: usize,
}

pub fn write_varint(buffer: &mut Vec<u8>, value: i32) {
    let mut remaining = value as u32;
    loop {
        if remaining & !0x7F == 0 {
            buffer.push(remaining as u8);
            return;
        }
        buffer.push(((remaining & 0x7F) | 0x80) as u8);
        remaining >>= 7;
    }
}

/// decode a varint from the front of `bytes`: (value, bytes consumed)
pub fn read_varint(bytes: &[u8]) -> Option<(i32, usize)> {
    let mut value: u32 = 0;
    for (index, byte) in bytes.iter().enumerate().take(5) {
        value |= ((byte & 0x7F) as u32) << (7 * index);
        if byte & 0x80 == 0 {
            return Some((value as i32, index + 1));
        }
    }
    None
}

fn packet(id: i32, body: &[u8]) -> Vec<u8> {
    let mut inner = Vec::new();
    write_varint(&mut inner, id);
    inner.extend_from_slice(body);
    let mut framed = Vec::new();
    write_varint(&mut framed, inner.len() as i32);
    framed.extend_from_slice(&inner);
    framed
}

pub fn handshake(host: &str, port: u16) -> Vec<u8> {
    let mut body = Vec::new();
    write_varint(&mut body, PROTOCOL_ANY);
    write_varint(&mut body, host.len() as i32);
    body.extend_from_slice(host.as_bytes());
    body.extend_from_slice(&port.to_be_bytes());
    write_varint(&mut body, 1); // next state: status
    packet(0x00, &body)
}

async fn read_varint_from(stream: &mut TcpStream) -> anyhow::Result<i32> {
    let mut collected = Vec::new();
    loop {
        let byte = stream.read_u8().await?;
        collected.push(byte);
        if let Some((value, _)) = read_varint(&collected) {
            return Ok(value);
        }
        anyhow::ensure!(collected.len() < 5, "varint longer than 5 bytes");
    }
}

/// flatten a chat component (string, {text, extra}) to plain text
pub fn plain_text(component: &Value) -> String {
    match component {
        Value::String(text) => text.clone(),
        Value::Object(map) => {
            let own = map.get("text").and_then(Value::as_str).unwrap_or_default().to_string();
            let extra = map
                .get("extra")
                .and_then(Value::as_array)
                .map(|parts| parts.iter().map(plain_text).collect::<String>())
                .unwrap_or_default();
            own + &extra
        }
        Value::Array(parts) => parts.iter().map(plain_text).collect(),
        _ => String::new(),
    }
}

pub fn parse_status(json: &Value, latency_ms: u64) -> PingResult {
    let advertised_mods = json
        .pointer("/forgeData/mods")
        .or_else(|| json.pointer("/modinfo/modList"))
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    PingResult {
        version_name: json.pointer("/version/name").and_then(Value::as_str).unwrap_or("?").to_string(),
        protocol: json.pointer("/version/protocol").and_then(Value::as_i64).unwrap_or(-1),
        players_online: json.pointer("/players/online").and_then(Value::as_i64).unwrap_or(0),
        players_max: json.pointer("/players/max").and_then(Value::as_i64).unwrap_or(0),
        motd: plain_text(json.get("description").unwrap_or(&Value::Null)),
        latency_ms,
        advertised_mods,
    }
}

pub async fn ping(host: &str, port: u16) -> anyhow::Result<PingResult> {
    let started = Instant::now();
    let mut stream = timeout(STEP_TIMEOUT, TcpStream::connect((host, port))).await??;
    stream.write_all(&handshake(host, port)).await?;
    stream.write_all(&packet(0x00, &[])).await?;
    let response = timeout(STEP_TIMEOUT, async {
        let _length = read_varint_from(&mut stream).await?;
        let packet_id = read_varint_from(&mut stream).await?;
        anyhow::ensure!(packet_id == 0, "expected a status response, got packet {packet_id}");
        let json_length = read_varint_from(&mut stream).await? as usize;
        let mut json = vec![0u8; json_length];
        stream.read_exact(&mut json).await?;
        Ok::<_, anyhow::Error>(json)
    })
    .await??;
    let latency_ms = started.elapsed().as_millis() as u64;
    let json: Value = serde_json::from_slice(&response)?;
    Ok(parse_status(&json, latency_ms))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varints_round_trip() {
        for value in [0, 1, 127, 128, 255, 25565, 2097151, i32::MAX, -1] {
            let mut buffer = Vec::new();
            write_varint(&mut buffer, value);
            assert_eq!(read_varint(&buffer), Some((value, buffer.len())));
        }
        let mut minus_one = Vec::new();
        write_varint(&mut minus_one, -1);
        assert_eq!(minus_one, vec![0xFF, 0xFF, 0xFF, 0xFF, 0x0F]);
    }

    #[test]
    fn handshake_matches_the_wiki_layout() {
        let bytes = handshake("localhost", 25565);
        // length, packet id 0, protocol -1 (5 bytes), host length 9, "localhost", port, state 1
        assert_eq!(bytes[1], 0x00);
        assert_eq!(&bytes[7..8], &[9]);
        assert_eq!(&bytes[8..17], b"localhost");
        assert_eq!(&bytes[17..19], &25565u16.to_be_bytes());
        assert_eq!(*bytes.last().unwrap(), 1);
        assert_eq!(bytes[0] as usize, bytes.len() - 1);
    }

    #[test]
    fn status_parsing_flattens_motd_and_counts_forge_mods() {
        let json = serde_json::json!({
            "version": {"name": "1.20.1", "protocol": 763},
            "players": {"online": 2, "max": 20},
            "description": {"text": "hello ", "extra": [{"text": "world"}]},
            "forgeData": {"mods": [{"modId": "a"}, {"modId": "b"}]}
        });
        let result = parse_status(&json, 12);
        assert_eq!(result.motd, "hello world");
        assert_eq!(result.advertised_mods, 2);
        assert_eq!(result.players_online, 2);
    }
}
