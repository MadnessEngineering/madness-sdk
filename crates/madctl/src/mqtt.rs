//! Just enough MQTT 3.1.1 for retained config: read one retained message,
//! publish one. A port of the claude-prime hooks' `utils/mqtt_publish.py`, so
//! both find the broker the same way.

use std::fmt;
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const TIMEOUT: Duration = Duration::from_secs(3);
/// After SUBACK, how long to wait for a retained message before deciding the
/// topic holds none. Brokers send retained messages right after the ack.
const RETAINED_GRACE: Duration = Duration::from_millis(600);

#[derive(Clone, Debug)]
pub struct Broker {
    pub host: String,
    pub port: u16,
}

impl fmt::Display for Broker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.host, self.port)
    }
}

impl Broker {
    /// `MADNESS_MQTT_HOST` / `MADNESS_MQTT_PORT` from the environment, else
    /// from `~/.mad/mqtt.env`, else localhost:1883.
    pub fn from_env(home: &Path) -> Broker {
        let shared = read_env_file(&home.join(".mad").join("mqtt.env"));
        let pick = |key: &str| {
            std::env::var(key)
                .ok()
                .filter(|v| !v.is_empty())
                .or_else(|| {
                    shared
                        .iter()
                        .find(|(k, _)| k == key)
                        .map(|(_, v)| v.clone())
                })
        };
        Broker {
            host: pick("MADNESS_MQTT_HOST").unwrap_or_else(|| "localhost".to_string()),
            port: pick("MADNESS_MQTT_PORT")
                .and_then(|p| p.parse().ok())
                .unwrap_or(1883),
        }
    }

    fn connect(&self, timeout: Duration) -> io::Result<TcpStream> {
        let addr = (self.host.as_str(), self.port)
            .to_socket_addrs()?
            .next()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "host has no address"))?;
        let mut stream = TcpStream::connect_timeout(&addr, timeout)?;
        stream.set_read_timeout(Some(timeout))?;
        stream.set_write_timeout(Some(timeout))?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        let client_id = format!("madctl-{}-{nanos:x}", std::process::id());
        // Protocol "MQTT" level 4 (3.1.1), clean session, keepalive 30s.
        let mut body = utf8("MQTT");
        body.extend([4, 0x02]);
        body.extend(30u16.to_be_bytes());
        body.extend(utf8(&client_id));
        stream.write_all(&packet(0x10, &body))?;
        let (header, ack) = read_packet(&mut stream)?;
        if header >> 4 != 2 || ack.len() < 2 || ack[1] != 0 {
            return Err(io::Error::new(
                io::ErrorKind::ConnectionRefused,
                "broker refused the connection",
            ));
        }
        Ok(stream)
    }

    /// The retained message on `topic`. `Ok(None)`: the broker answered and
    /// holds none. `Err`: it couldn't be asked.
    pub fn fetch_retained(&self, topic: &str, timeout: Duration) -> io::Result<Option<Vec<u8>>> {
        let mut stream = self.connect(timeout)?;
        let mut body = 1u16.to_be_bytes().to_vec(); // packet id
        body.extend(utf8(topic));
        body.push(0); // requested QoS 0
        stream.write_all(&packet(0x82, &body))?;

        let mut deadline = Instant::now() + timeout;
        let mut subscribed = false;
        let result = loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break if subscribed {
                    Ok(None)
                } else {
                    Err(timed_out())
                };
            }
            stream.set_read_timeout(Some(left))?;
            match read_packet(&mut stream) {
                Ok((header, body)) => match header >> 4 {
                    9 if !subscribed => {
                        subscribed = true;
                        deadline = deadline.min(Instant::now() + RETAINED_GRACE);
                    }
                    3 if header & 0x01 == 1 => break publish_payload(header, &body).map(Some),
                    _ => {}
                },
                Err(e)
                    if subscribed
                        && matches!(
                            e.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                        ) =>
                {
                    break Ok(None);
                }
                Err(e) => break Err(e),
            }
        };
        let _ = stream.write_all(&[0xE0, 0x00]); // DISCONNECT
        result
    }

    /// Publish `payload` retained at QoS 0. An empty payload clears the
    /// topic's retained message.
    pub fn publish_retained(
        &self,
        topic: &str,
        payload: &[u8],
        timeout: Duration,
    ) -> io::Result<()> {
        let mut stream = self.connect(timeout)?;
        let mut body = utf8(topic);
        body.extend_from_slice(payload);
        stream.write_all(&packet(0x31, &body))?;
        stream.write_all(&[0xE0, 0x00])?;
        stream.flush()
    }
}

fn read_env_file(path: &Path) -> Vec<(String, String)> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| {
            let v = v.trim().trim_matches(|c| c == '"' || c == '\'');
            (k.trim().to_string(), v.to_string())
        })
        .collect()
}

fn timed_out() -> io::Error {
    io::Error::new(
        io::ErrorKind::TimedOut,
        "broker didn't answer the subscription",
    )
}

fn utf8(s: &str) -> Vec<u8> {
    let mut out = (s.len() as u16).to_be_bytes().to_vec();
    out.extend_from_slice(s.as_bytes());
    out
}

fn packet(header: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![header];
    let mut n = body.len();
    loop {
        let byte = (n % 128) as u8;
        n /= 128;
        out.push(if n > 0 { byte | 0x80 } else { byte });
        if n == 0 {
            break;
        }
    }
    out.extend_from_slice(body);
    out
}

fn read_packet(stream: &mut TcpStream) -> io::Result<(u8, Vec<u8>)> {
    let mut byte = [0u8; 1];
    stream.read_exact(&mut byte)?;
    let header = byte[0];
    let (mut length, mut shift) = (0usize, 0u32);
    loop {
        stream.read_exact(&mut byte)?;
        length |= ((byte[0] & 0x7F) as usize) << shift;
        if byte[0] & 0x80 == 0 {
            break;
        }
        shift += 7;
        if shift > 21 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "bad packet length",
            ));
        }
    }
    let mut body = vec![0u8; length];
    stream.read_exact(&mut body)?;
    Ok((header, body))
}

fn publish_payload(header: u8, body: &[u8]) -> io::Result<Vec<u8>> {
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "malformed PUBLISH");
    let topic_len = u16::from_be_bytes([
        *body.first().ok_or_else(bad)?,
        *body.get(1).ok_or_else(bad)?,
    ]);
    let mut start = 2 + topic_len as usize;
    if (header >> 1) & 0x03 > 0 {
        start += 2; // packet id
    }
    body.get(start..).map(<[u8]>::to_vec).ok_or_else(bad)
}
