use std::io::{Read, Write};
use std::net::{IpAddr, TcpListener, UdpSocket};
use std::process::Command;
use std::time::{Duration, Instant};

const APP_ADDRESS: &str = "127.0.0.1:47680";
const PAGE: &str = include_str!("../web/index.html");
const MAX_REQUEST_SIZE: usize = 8192;
const MAX_DISCOVERED_DEVICES: usize = 64;

#[derive(Debug, PartialEq, Eq)]
struct Device {
    address: IpAddr,
    server: String,
    location: String,
    usn: String,
}

fn main() -> std::io::Result<()> {
    let listener = TcpListener::bind(APP_ADDRESS)?;
    let url = format!("http://{APP_ADDRESS}");
    println!("Starnet Remote is running at {url}");
    if let Err(error) = open_browser(&url) {
        eprintln!("Could not open a browser automatically: {error}");
        eprintln!("Open {url} in your browser.");
    }

    for incoming in listener.incoming() {
        match incoming {
            Ok(stream) => {
                if let Err(error) = handle_request(stream) {
                    eprintln!("Request failed: {error}");
                }
            }
            Err(error) => eprintln!("Connection failed: {error}"),
        }
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn open_browser(url: &str) -> std::io::Result<()> {
    Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn()
        .map(|_| ())
}

#[cfg(target_os = "macos")]
fn open_browser(url: &str) -> std::io::Result<()> {
    Command::new("open").arg(url).spawn().map(|_| ())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn open_browser(url: &str) -> std::io::Result<()> {
    Command::new("xdg-open").arg(url).spawn().map(|_| ())
}

#[cfg(not(any(windows, unix)))]
fn open_browser(_url: &str) -> std::io::Result<()> {
    Ok(())
}

fn handle_request(mut stream: std::net::TcpStream) -> std::io::Result<()> {
    let mut request = Vec::with_capacity(1024);
    let mut chunk = [0; 1024];
    while request.len() < MAX_REQUEST_SIZE && !request.windows(4).any(|part| part == b"\r\n\r\n") {
        let count = stream.read(&mut chunk)?;
        if count == 0 {
            break;
        }
        request.extend_from_slice(&chunk[..count]);
    }

    let request_line = request
        .split(|byte| *byte == b'\n')
        .next()
        .and_then(|line| std::str::from_utf8(line).ok())
        .unwrap_or("")
        .trim_end_matches('\r');
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");

    let (status, content_type, body) = match (method, path) {
        ("GET", "/") => ("200 OK", "text/html; charset=utf-8", PAGE.to_owned()),
        ("GET", "/api/discover") => match discover_ssdp() {
            Ok(devices) => (
                "200 OK",
                "application/json; charset=utf-8",
                devices_json(&devices),
            ),
            Err(error) => (
                "500 Internal Server Error",
                "application/json; charset=utf-8",
                format!("{{\"error\":{}}}", json_string(&error.to_string())),
            ),
        },
        _ => (
            "404 Not Found",
            "text/plain; charset=utf-8",
            "Not found".to_owned(),
        ),
    };

    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\r\n{body}",
        body.len()
    )
}

fn discover_ssdp() -> std::io::Result<Vec<Device>> {
    let socket = UdpSocket::bind("0.0.0.0:0")?;
    socket.set_read_timeout(Some(Duration::from_millis(200)))?;
    let query = concat!(
        "M-SEARCH * HTTP/1.1\r\n",
        "HOST: 239.255.255.250:1900\r\n",
        "MAN: \"ssdp:discover\"\r\n",
        "MX: 1\r\n",
        "ST: ssdp:all\r\n\r\n"
    );
    socket.send_to(query.as_bytes(), "239.255.255.250:1900")?;

    let deadline = Instant::now() + Duration::from_secs(3);
    let mut devices = Vec::new();
    let mut packet = [0; 4096];
    while Instant::now() < deadline && devices.len() < MAX_DISCOVERED_DEVICES {
        match socket.recv_from(&mut packet) {
            Ok((size, source)) => {
                let response = String::from_utf8_lossy(&packet[..size]);
                if let Some(device) = parse_ssdp_response(&response, source.ip()) {
                    if !devices.iter().any(|known: &Device| {
                        known.address == device.address && known.location == device.location
                    }) {
                        devices.push(device);
                    }
                }
            }
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock
                    || error.kind() == std::io::ErrorKind::TimedOut => {}
            Err(error) => return Err(error),
        }
    }
    Ok(devices)
}

fn parse_ssdp_response(response: &str, address: IpAddr) -> Option<Device> {
    if !response
        .lines()
        .next()?
        .trim_end_matches('\r')
        .starts_with("HTTP/1.1 200")
    {
        return None;
    }

    let mut server = String::new();
    let mut location = String::new();
    let mut usn = String::new();
    for line in response.lines().skip(1) {
        let Some((name, value)) = line.trim_end_matches('\r').split_once(':') else {
            continue;
        };
        let value = value.trim().to_owned();
        match name.trim().to_ascii_lowercase().as_str() {
            "server" => server = value,
            "location" => location = value,
            "usn" => usn = value,
            _ => {}
        }
    }
    if location.is_empty() && server.is_empty() && usn.is_empty() {
        return None;
    }
    Some(Device {
        address,
        server,
        location,
        usn,
    })
}

fn devices_json(devices: &[Device]) -> String {
    let entries = devices
        .iter()
        .map(|device| {
            format!(
                "{{\"address\":{},\"server\":{},\"location\":{},\"usn\":{}}}",
                json_string(&device.address.to_string()),
                json_string(&device.server),
                json_string(&device.location),
                json_string(&device.usn)
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!("{{\"devices\":[{entries}]}}")
}

fn json_string(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len() + 2);
    escaped.push('"');
    for character in value.chars() {
        match character {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            character if character.is_control() => {
                use std::fmt::Write as _;
                let _ = write!(escaped, "\\u{:04x}", character as u32);
            }
            character => escaped.push(character),
        }
    }
    escaped.push('"');
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ssdp_device_headers_case_insensitively() {
        let response = "HTTP/1.1 200 OK\r\nsErVeR: receiver/1\r\nLOCATION: http://192.168.1.8/device.xml\r\nUSN: uuid:receiver\r\n\r\n";
        let device = parse_ssdp_response(response, "192.168.1.8".parse().unwrap()).unwrap();

        assert_eq!(device.server, "receiver/1");
        assert_eq!(device.location, "http://192.168.1.8/device.xml");
        assert_eq!(device.usn, "uuid:receiver");
    }

    #[test]
    fn ignores_non_ssdp_success_responses() {
        assert!(parse_ssdp_response(
            "HTTP/1.1 404 Not Found\r\n\r\n",
            "127.0.0.1".parse().unwrap()
        )
        .is_none());
    }

    #[test]
    fn escapes_untrusted_strings_in_json() {
        assert_eq!(json_string("a\"b\\c\n"), "\"a\\\"b\\\\c\\n\"");
    }
}
