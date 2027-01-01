use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use url::Url;

use super::{Failure, LabelAction, Match};
use crate::build::process::{local_tool, wrapped_command};

pub(super) struct Query {
    pub active: PathBuf,
    pub action: LabelAction,
    pub line: u32,
    pub character: u32,
    pub documents: BTreeMap<PathBuf, String>,
}

// The bridge uses one-based lines and zero-based UTF-16 offsets within a line.
pub(super) fn valid_position(text: &str, line: u32, character: u32) -> bool {
    let Some(row) = line
        .checked_sub(1)
        .and_then(|n| text.split('\n').nth(n as usize))
    else {
        return false;
    };
    let mut offset = 0;
    for ch in row.trim_end_matches('\r').chars() {
        if offset == character as usize {
            return true;
        }
        offset += ch.len_utf16();
    }
    offset == character as usize
}

fn protocol() -> Failure {
    Failure::new(
        "texlab",
        "TexLab did not return a usable response. Check your TexLab installation and retry.",
    )
}

fn uri(path: &Path) -> Result<String, Failure> {
    Url::from_file_path(path)
        .map(String::from)
        .map_err(|_| protocol())
}

impl Query {
    // Each explicit request owns a short-lived server and a consistent set of editor snapshots.
    pub fn run(&self, root: &Path, canceled: &AtomicBool) -> Result<Match, Failure> {
        let (tool, search) = local_tool("texlab", root).ok_or_else(|| {
            Failure::new(
                "texlab",
                "Install TexLab, add its directory to PATH, and restart TeXCraft Studio to use label tools.",
            )
        })?;
        let mut command = Command::new(tool);
        command
            .current_dir(root)
            .env("PATH", search)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = wrapped_command(command).spawn().map_err(|_| protocol())?;
        let input = child.stdin().take().ok_or_else(protocol)?;
        let output = child.stdout().take().ok_or_else(protocol)?;
        let (tx, rx) = mpsc::channel();
        let deadline = Instant::now() + Duration::from_secs(10);
        std::thread::scope(|scope| {
            scope.spawn(move || {
                let mut client = Client {
                    input,
                    output: BufReader::new(output),
                };
                let _ = tx.send(self.exchange(root, &mut client));
            });
            let result = loop {
                if canceled.load(Ordering::Acquire) {
                    break Err(Failure::stale());
                }
                if Instant::now() >= deadline {
                    break Err(Failure::new("texlab", "TexLab timed out. Try again."));
                }
                match rx.recv_timeout(Duration::from_millis(40)) {
                    Ok(result) => break result,
                    Err(RecvTimeoutError::Disconnected) => break Err(protocol()),
                    Err(RecvTimeoutError::Timeout) => {}
                }
            };
            // Unblock a pending pipe read on timeout, cancellation, or malformed output.
            if child.try_wait().ok().flatten().is_none() {
                let _ = child.kill();
            }
            let _ = child.wait();
            result
        })
    }

    fn exchange(
        &self,
        root: &Path,
        client: &mut Client<impl Write, impl BufRead>,
    ) -> Result<Match, Failure> {
        client.request(
            1,
            "initialize",
            json!({
                "processId": null, "rootUri": uri(root)?,
                "capabilities": { "textDocument": { "definition": { "linkSupport": true } } }
            }),
        )?;
        client.notify("initialized", json!({}))?;
        for (path, text) in &self.documents {
            let language = if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("bib"))
            {
                "bibtex"
            } else {
                "latex"
            };
            client.notify("textDocument/didOpen", json!({
                "textDocument": { "uri": uri(path)?, "languageId": language, "version": 1, "text": text }
            }))?;
        }
        let method = match self.action {
            LabelAction::Complete => "textDocument/completion",
            LabelAction::Definition => "textDocument/definition",
        };
        let response = client.request(
            2,
            method,
            json!({
                "textDocument": { "uri": uri(&self.active)? },
                "position": { "line": self.line - 1, "character": self.character }
            }),
        )?;
        client.request(3, "shutdown", Value::Null)?;
        client.notify("exit", Value::Null)?;
        decode(self.action, &response)
    }
}

fn decode(action: LabelAction, value: &Value) -> Result<Match, Failure> {
    match action {
        LabelAction::Complete => {
            // Never execute edits, snippets, or commands supplied by the language server.
            let labels = value
                .get("items")
                .unwrap_or(value)
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|item| item.get("label")?.as_str())
                .filter(|s| !s.is_empty() && s.len() <= 512 && !s.contains(['{', '}', '\r', '\n']))
                .map(str::to_owned)
                .collect();
            Ok(Match::Labels(labels))
        }
        LabelAction::Definition => {
            let hit = value
                .as_array()
                .and_then(|items| items.first())
                .unwrap_or(value);
            let name = hit
                .get("targetUri")
                .or_else(|| hit.get("uri"))
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    Failure::new(
                        "definition",
                        "TexLab could not find a definition at the cursor.",
                    )
                })?;
            let url = Url::parse(name).map_err(|_| protocol())?;
            if url.scheme() != "file" || url.host_str().is_some() {
                return Err(protocol());
            }
            let path = url.to_file_path().map_err(|_| protocol())?;
            let start = &hit.get("targetSelectionRange").unwrap_or(&hit["range"])["start"];
            let number = |key: &str| {
                start[key]
                    .as_u64()
                    .and_then(|v| u32::try_from(v).ok())
                    .ok_or_else(protocol)
            };
            let line = number("line")?.checked_add(1).ok_or_else(protocol)?;
            Ok(Match::Source {
                path,
                line,
                character: number("character")?,
            })
        }
    }
}

struct Client<W, R> {
    input: W,
    output: R,
}

impl<W: Write, R: BufRead> Client<W, R> {
    fn send(&mut self, message: Value) -> Result<(), Failure> {
        let body = message.to_string();
        write!(self.input, "Content-Length: {}\r\n\r\n{body}", body.len())
            .and_then(|_| self.input.flush())
            .map_err(|_| protocol())
    }

    fn notify(&mut self, method: &str, params: Value) -> Result<(), Failure> {
        self.send(json!({"jsonrpc":"2.0", "method":method, "params":params}))
    }

    fn request(&mut self, id: u32, method: &str, params: Value) -> Result<Value, Failure> {
        self.send(json!({"jsonrpc":"2.0", "method":method, "params":params, "id":id}))?;
        loop {
            let message = read_message(&mut self.output)?;
            if message.get("method").is_some() {
                // Ignore notifications and decline any server-initiated requests.
                if let Some(server_id) = message.get("id") {
                    self.send(json!({"jsonrpc":"2.0","id":server_id,
                        "error":{"code":-32601,"message":"Unsupported method"}}))?;
                }
            } else if message["id"] == id {
                return message.get("result").cloned().ok_or_else(protocol);
            }
        }
    }
}

fn read_message(reader: &mut impl BufRead) -> Result<Value, Failure> {
    let mut header = reader.by_ref().take(8192);
    let mut length = None;
    loop {
        let mut line = String::new();
        if header.read_line(&mut line).map_err(|_| protocol())? == 0 {
            return Err(protocol());
        }
        if line == "\r\n" {
            break;
        }
        if let Some(n) = line.strip_prefix("Content-Length:") {
            length = n.trim().parse::<usize>().ok();
        }
    }
    let size = length
        .filter(|n| *n <= 8 * 1024 * 1024)
        .ok_or_else(protocol)?;
    let mut body = vec![0; size];
    reader.read_exact(&mut body).map_err(|_| protocol())?;
    serde_json::from_slice(&body).map_err(|_| protocol())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_utf16_positions_and_rejects_split_surrogates() {
        for text in ["Intro\r\né📝a\r\n", "Intro\né📝a\n"] {
            for offset in [0, 1, 3, 4] {
                assert!(valid_position(text, 2, offset));
            }
            for offset in [2, 5] {
                assert!(!valid_position(text, 2, offset));
            }
            assert!(valid_position(text, 3, 0));
            assert!(!valid_position(text, 0, 0));
        }
    }

    #[test]
    fn protocol_uses_byte_lengths_and_ignores_server_commands() {
        let mut client = Client {
            input: Vec::new(),
            output: &b""[..],
        };
        client
            .notify("window/logMessage", json!({"message":"α📝"}))
            .unwrap();
        client
            .send(json!({"jsonrpc":"2.0","id":1,"result":42}))
            .unwrap();
        let mut reader = Client {
            input: Vec::new(),
            output: client.input.as_slice(),
        };
        assert_eq!(reader.request(1, "initialize", Value::Null).unwrap(), 42);
        assert!(read_message(&mut &b"Content-Length: 1000000000\r\n\r\n"[..]).is_err());
        let items =
            json!({"items":[{"label":"sec:data","command":"ignored"},{"label":"bad\nlabel"}]});
        assert!(
            matches!(decode(LabelAction::Complete,&items),Ok(Match::Labels(l)) if l == ["sec:data"])
        );
        assert!(
            decode(
                LabelAction::Definition,
                &json!({"targetUri":"https://example.com"})
            )
            .is_err()
        );
    }
}
