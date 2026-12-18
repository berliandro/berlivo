//! Read-only MCP server over stdio exposing recorded meetings.
//!
//! Tools: `list_meetings`, `search_transcripts`, `get_transcript`,
//! `get_meeting_notes`, `get_chapters`. Resource: `berlivo-meeting://<id>`
//! (and `hex-meeting://<id>` for drop-in compatibility). The server reads
//! files and never starts the app or changes anything.

use std::io::{BufRead, Write};
use std::path::PathBuf;

use chrono::{Local, TimeZone};
use serde_json::{json, Value};

use crate::meetings::{
    format_clock, parse_since, to_markdown, transcript_range_markdown, Meeting, MeetingStatus,
    MeetingStore,
};
/// Build the JSON-RPC response for one request; notifications return `None`.
pub fn handle_request(store: &MeetingStore, request: &Value) -> Option<Value> {
    let id = request.get("id").cloned();
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    id.as_ref()?;
    let params = request.get("params").cloned().unwrap_or(Value::Null);
    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": params.get("protocolVersion").and_then(Value::as_str).unwrap_or("2025-06-18"),
            "capabilities": { "tools": { "listChanged": false }, "resources": { "subscribe": false, "listChanged": false } },
            "serverInfo": { "name": "berlivo", "title": "Berlivo Meetings", "version": env!("CARGO_PKG_VERSION") },
            "instructions": "Read-only access to Berlivo meeting transcripts, notes and chapters. Nothing here records, edits or deletes."
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tool_definitions() })),
        "tools/call" => call_tool(store, &params),
        "resources/list" => Ok(resources_list(store)),
        "resources/templates/list" => Ok(json!({ "resourceTemplates": [{
            "uriTemplate": "berlivo-meeting://{meeting_id}",
            "name": "Meeting transcript and notes",
            "mimeType": "text/markdown"
        }]})),
        "resources/read" => read_resource(store, &params),
        other => Err((-32601, format!("method not found: {other}"))),
    };
    Some(match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => {
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
        }
    })
}

fn tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "list_meetings",
            "description": "List meetings newest first: id, title, start, duration, status, transcript kind, participants, notes flag. Filters: since, until, query, limit (default 20, max 200), include_in_progress.",
            "inputSchema": {"type": "object", "properties": {
                "since": {"type": "string", "description": "3d, today, YYYY-MM-DD or RFC 3339"},
                "until": {"type": "string"},
                "query": {"type": "string"},
                "limit": {"type": "integer", "minimum": 1, "maximum": 200},
                "include_in_progress": {"type": "boolean"}
            }}
        }),
        json!({
            "name": "search_transcripts",
            "description": "Ranked passages across meeting transcripts (stemmed and fuzzy; quote a phrase for exact matching). Returns meeting id, title, speaker, offset, snippet and match counts.",
            "inputSchema": {"type": "object", "required": ["query"], "properties": {
                "query": {"type": "string"},
                "meeting_id": {"type": "string"},
                "since": {"type": "string"},
                "limit": {"type": "integer", "minimum": 1, "maximum": 50}
            }}
        }),
        json!({
            "name": "get_transcript",
            "description": "Merged speaker turns with mm:ss offsets and local clock times. Optional start/end (or from/to) in mm:ss or seconds, speaker you/them/all, max_chars (default 20000) and cursor.",
            "inputSchema": {"type": "object", "required": ["meeting_id"], "properties": {
                "meeting_id": {"type": "string"},
                "start": {"type": "string"},
                "end": {"type": "string"},
                "from": {"type": "string"},
                "to": {"type": "string"},
                "speaker": {"type": "string", "enum": ["all", "you", "them"]},
                "max_chars": {"type": "integer", "minimum": 100},
                "cursor": {"type": "string"}
            }}
        }),
        json!({
            "name": "get_meeting_notes",
            "description": "The stored title and summary (at most two sentences). Never generates notes.",
            "inputSchema": {"type": "object", "required": ["meeting_id"], "properties": {"meeting_id": {"type": "string"}}}
        }),
        json!({
            "name": "get_chapters",
            "description": "Topics with name, one-line summary and start/end offsets. Never generates chapters.",
            "inputSchema": {"type": "object", "required": ["meeting_id"], "properties": {"meeting_id": {"type": "string"}}}
        }),
    ]
}

fn call_tool(store: &MeetingStore, params: &Value) -> Result<Value, (i32, String)> {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let payload = match name {
        "list_meetings" => list_meetings(store, &args),
        "search_transcripts" => search_transcripts(store, &args),
        "get_transcript" => get_transcript(store, &args),
        "get_meeting_notes" => get_meeting_notes(store, &args),
        "get_chapters" => get_chapters(store, &args),
        other => return Err((-32602, format!("unknown tool: {other}"))),
    };
    match payload {
        Ok(value) => Ok(json!({
            "content": [{ "type": "text", "text": serde_json::to_string_pretty(&value).unwrap_or_default() }],
            "structuredContent": value,
            "isError": false
        })),
        Err(message) => Ok(json!({
            "content": [{ "type": "text", "text": message }],
            "isError": true
        })),
    }
}

fn arg_str<'a>(args: &'a Value, names: &[&str]) -> Option<&'a str> {
    names
        .iter()
        .find_map(|n| args.get(*n).and_then(Value::as_str))
}

fn resolve_meeting(store: &MeetingStore, args: &Value) -> Result<Meeting, String> {
    let id =
        arg_str(args, &["meeting_id", "id"]).ok_or_else(|| "meeting_id is required".to_owned())?;
    store
        .find(id)
        .cloned()
        .ok_or_else(|| format!("meeting not found: {id}"))
}

fn list_meetings(store: &MeetingStore, args: &Value) -> Result<Value, String> {
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(20)
        .clamp(1, 200) as usize;
    let since = arg_str(args, &["since"]).and_then(parse_since);
    let until = arg_str(args, &["until"]).and_then(crate::history::parse_until);
    let include = args
        .get("include_in_progress")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let query = arg_str(args, &["query"]).map(str::to_lowercase);
    let rows: Vec<Value> = store
        .list(since, include)
        .into_iter()
        .filter(|m| until.is_none_or(|u| m.started_at_ms < u))
        .filter(|m| {
            query.as_ref().is_none_or(|q| {
                format!(
                    "{} {} {}",
                    m.title,
                    m.notes.clone().unwrap_or_default(),
                    m.tags.join(" ")
                )
                .to_lowercase()
                .contains(q)
            })
        })
        .take(limit)
        .map(|m| meeting_summary(&m))
        .collect();
    Ok(json!({ "meetings": rows, "count": rows.len() }))
}

fn meeting_summary(m: &Meeting) -> Value {
    let mut participants: Vec<String> = Vec::new();
    for seg in &m.segments {
        if !participants.contains(&seg.speaker) {
            participants.push(seg.speaker.clone());
        }
    }
    let start = Local
        .timestamp_millis_opt(m.started_at_ms)
        .single()
        .map(|dt| dt.to_rfc3339())
        .unwrap_or_default();
    json!({
        "id": m.id,
        "title": m.title,
        "start": start,
        "started_at_ms": m.started_at_ms,
        "duration": m.duration_label(),
        "duration_ms": m.duration_ms,
        "status": status_str(m.status),
        "transcript_kind": if m.segments.is_empty() { "none" } else { "final" },
        "participants": participants,
        "has_notes": m.notes.is_some(),
        "has_audio": m.audio_retained,
        "tags": m.tags,
    })
}

fn status_str(status: MeetingStatus) -> &'static str {
    match status {
        MeetingStatus::Recording => "recording",
        MeetingStatus::Stopping => "stopping",
        MeetingStatus::Transcribing => "transcribing",
        MeetingStatus::Finished => "finished",
        MeetingStatus::Failed => "failed",
    }
}

fn search_transcripts(store: &MeetingStore, args: &Value) -> Result<Value, String> {
    let query = arg_str(args, &["query"]).ok_or_else(|| "query is required".to_owned())?;
    let meeting_id = arg_str(args, &["meeting_id"]);
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(10)
        .clamp(1, 50) as usize;
    let since = arg_str(args, &["since"]).and_then(parse_since);
    let hits: Vec<Value> = store
        .search(query, meeting_id, 100)
        .into_iter()
        .filter(|h| {
            since.is_none_or(|s| {
                store
                    .get(&h.meeting_id)
                    .is_some_and(|m| m.started_at_ms >= s)
            })
        })
        .take(limit)
        .map(|h| {
            json!({
                "meeting_id": h.meeting_id,
                "title": h.title,
                "speaker": h.speaker,
                "offset_ms": h.offset_ms,
                "offset": format_clock(h.offset_ms),
                "snippet": h.snippet,
                "score": h.score,
                "matched_terms": h.matched_terms
            })
        })
        .collect();
    Ok(json!({ "hits": hits, "count": hits.len() }))
}

fn get_transcript(store: &MeetingStore, args: &Value) -> Result<Value, String> {
    let meeting = resolve_meeting(store, args)?;
    let start_ms = arg_str(args, &["start", "from"])
        .and_then(crate::meetings::parse_clock_ms)
        .unwrap_or(0);
    let end_ms = arg_str(args, &["end", "to"])
        .and_then(crate::meetings::parse_clock_ms)
        .unwrap_or_else(|| {
            meeting
                .duration_ms
                .max(meeting.started_at_ms.unsigned_abs())
                .max(u64::MAX / 4)
        });
    let end_ms = if end_ms == 0 { u64::MAX / 4 } else { end_ms };
    let speaker = arg_str(args, &["speaker"]).unwrap_or("all");
    let max_chars = args
        .get("max_chars")
        .and_then(Value::as_u64)
        .unwrap_or(20_000)
        .max(100) as usize;
    let cursor: usize = arg_str(args, &["cursor"])
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);

    // Build turns inside the range.
    let mut turns: Vec<Value> = Vec::new();
    for seg in &meeting.segments {
        if seg.end_ms < start_ms || seg.start_ms > end_ms {
            continue;
        }
        let wanted = match speaker.to_ascii_lowercase().as_str() {
            "all" | "" => true,
            "you" => seg.speaker.eq_ignore_ascii_case("you"),
            "them" => !seg.speaker.eq_ignore_ascii_case("you"),
            other => seg.speaker.eq_ignore_ascii_case(other),
        };
        if !wanted {
            continue;
        }
        let clock = Local
            .timestamp_millis_opt(meeting.started_at_ms + seg.start_ms as i64)
            .single()
            .map(|dt| dt.format("%H:%M:%S").to_string())
            .unwrap_or_default();
        turns.push(json!({
            "speaker": seg.speaker,
            "offset_ms": seg.start_ms,
            "offset": format_clock(seg.start_ms),
            "clock": clock,
            "text": seg.text
        }));
    }
    // Paginate turns by character budget.
    let mut out = Vec::new();
    let mut used = 0usize;
    let mut next_cursor = None;
    for (index, turn) in turns.iter().enumerate().skip(cursor) {
        let len = turn
            .get("text")
            .and_then(Value::as_str)
            .map(|s| s.chars().count() + 24)
            .unwrap_or(0);
        if used + len > max_chars && !out.is_empty() {
            next_cursor = Some((index).to_string());
            break;
        }
        used += len;
        out.push(turn.clone());
    }
    let mut response = json!({
        "meeting_id": meeting.id,
        "title": meeting.title,
        "started_at": Local.timestamp_millis_opt(meeting.started_at_ms).single().map(|d| d.to_rfc3339()).unwrap_or_default(),
        "transcript_kind": if meeting.segments.is_empty() { "none" } else { "final" },
        "turns": out,
        "has_more": next_cursor.is_some(),
    });
    if let Some(cursor) = next_cursor {
        response["next_cursor"] = Value::String(cursor);
    }
    Ok(response)
}

fn get_meeting_notes(store: &MeetingStore, args: &Value) -> Result<Value, String> {
    let meeting = resolve_meeting(store, args)?;
    Ok(json!({
        "meeting_id": meeting.id,
        "title": meeting.title,
        "notes": meeting.notes,
        "has_notes": meeting.notes.is_some(),
    }))
}

fn get_chapters(store: &MeetingStore, args: &Value) -> Result<Value, String> {
    let meeting = resolve_meeting(store, args)?;
    let chapters: Vec<Value> = meeting
        .chapters
        .iter()
        .map(|c| {
            json!({
                "title": c.title,
                "summary": c.summary,
                "start_ms": c.start_ms,
                "end_ms": c.end_ms,
                "start": format_clock(c.start_ms),
                "end": format_clock(c.end_ms)
            })
        })
        .collect();
    Ok(json!({ "meeting_id": meeting.id, "chapters": chapters }))
}

fn resources_list(store: &MeetingStore) -> Value {
    let resources: Vec<Value> = store
        .meetings
        .iter()
        .map(|m| {
            json!({
                "uri": format!("berlivo-meeting://{}", m.id),
                "name": m.title,
                "description": format!("{} · {} turns", m.duration_label(), m.segments.len()),
                "mimeType": "text/markdown"
            })
        })
        .collect();
    json!({ "resources": resources })
}

fn read_resource(store: &MeetingStore, params: &Value) -> Result<Value, (i32, String)> {
    let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
    let id = uri
        .strip_prefix("berlivo-meeting://")
        .or_else(|| uri.strip_prefix("hex-meeting://"))
        .ok_or_else(|| (-32602, format!("unsupported resource URI: {uri}")))?;
    let meeting = store
        .find(id)
        .ok_or_else(|| (-32002, format!("meeting not found: {id}")))?;
    let markdown = to_markdown(meeting, true, None);
    Ok(json!({
        "contents": [{ "uri": uri, "mimeType": "text/markdown", "text": markdown }]
    }))
}

/// Optional resource helper for CLI use.
pub fn transcript_markdown(
    meeting: &Meeting,
    from_ms: u64,
    to_ms: u64,
    speaker: Option<&str>,
) -> String {
    transcript_range_markdown(meeting, from_ms, to_ms, speaker)
}

/// Serve MCP over stdin/stdout until EOF. Logs go to stderr only.
pub fn serve_stdio(meetings_dir: PathBuf) -> anyhow::Result<()> {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(line) => line,
            Err(_) => break,
        };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let request: Value = match serde_json::from_str(line) {
            Ok(value) => value,
            Err(error) => {
                let response = json!({
                    "jsonrpc": "2.0", "id": null,
                    "error": { "code": -32700, "message": format!("parse error: {error}") }
                });
                writeln!(out, "{response}")?;
                out.flush()?;
                continue;
            }
        };
        // Reload the store on each call so newly finished meetings appear.
        let store = MeetingStore::load(&meetings_dir);
        if let Some(response) = handle_request(&store, &request) {
            writeln!(out, "{}", serde_json::to_string(&response)?)?;
            out.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meetings::MeetingSegment;

    fn store() -> (tempfile::TempDir, MeetingStore) {
        let dir = tempfile::tempdir().expect("dir");
        let mut store = MeetingStore::load(dir.path());
        let meeting = Meeting {
            id: "mtg-001".into(),
            title: "Release planning".into(),
            started_at_ms: 1_797_500_000_000,
            duration_ms: 120_000,
            status: MeetingStatus::Finished,
            notes: Some("The team reviewed the launch. Friday is confirmed.".into()),
            chapters: vec![crate::meetings::Chapter {
                title: "Launch".into(),
                summary: "Confirm Friday launch".into(),
                start_ms: 0,
                end_ms: 120_000,
            }],
            segments: vec![
                MeetingSegment {
                    speaker: "You".into(),
                    start_ms: 0,
                    end_ms: 5000,
                    text: "Let's review the release schedule for Friday.".into(),
                },
                MeetingSegment {
                    speaker: "Speaker 2".into(),
                    start_ms: 6000,
                    end_ms: 12000,
                    text: "Parser tests pass and docs are ready.".into(),
                },
            ],
            ..Default::default()
        };
        store.upsert(meeting).expect("save");
        (dir, store)
    }

    #[test]
    fn initialize_and_tools_list_work() {
        let (_dir, store) = store();
        let init = handle_request(&store, &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}})).expect("response");
        assert_eq!(init["result"]["serverInfo"]["name"], "berlivo");
        assert!(handle_request(
            &store,
            &json!({"jsonrpc":"2.0","method":"notifications/initialized"})
        )
        .is_none());
        let tools = handle_request(
            &store,
            &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        )
        .expect("tools");
        let names: Vec<&str> = tools["result"]["tools"]
            .as_array()
            .expect("array")
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert_eq!(
            names,
            vec![
                "list_meetings",
                "search_transcripts",
                "get_transcript",
                "get_meeting_notes",
                "get_chapters"
            ]
        );
    }

    #[test]
    fn tool_calls_return_structured_content() {
        let (_dir, store) = store();
        let listed = handle_request(&store, &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_meetings","arguments":{}}})).expect("resp");
        assert_eq!(listed["result"]["structuredContent"]["count"], 1);
        assert_eq!(
            listed["result"]["structuredContent"]["meetings"][0]["participants"][1],
            "Speaker 2"
        );

        let search = handle_request(&store, &json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"search_transcripts","arguments":{"query":"parser test"}}})).expect("resp");
        let hits = search["result"]["structuredContent"]["hits"]
            .as_array()
            .expect("hits");
        assert!(!hits.is_empty());
        assert_eq!(hits[0]["meeting_id"], "mtg-001");

        let transcript = handle_request(&store, &json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"get_transcript","arguments":{"meeting_id":"mtg-001","speaker":"them"}}})).expect("resp");
        let turns = transcript["result"]["structuredContent"]["turns"]
            .as_array()
            .expect("turns");
        assert_eq!(turns.len(), 1);
        assert_eq!(turns[0]["speaker"], "Speaker 2");

        let notes = handle_request(&store, &json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"get_meeting_notes","arguments":{"meeting_id":"latest"}}})).expect("resp");
        assert_eq!(notes["result"]["structuredContent"]["has_notes"], true);

        let chapters = handle_request(&store, &json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"get_chapters","arguments":{"meeting_id":"mtg-001"}}})).expect("resp");
        assert_eq!(
            chapters["result"]["structuredContent"]["chapters"][0]["title"],
            "Launch"
        );
    }

    #[test]
    fn resources_list_and_read_work() {
        let (_dir, store) = store();
        let list = handle_request(
            &store,
            &json!({"jsonrpc":"2.0","id":8,"method":"resources/list"}),
        )
        .expect("resp");
        assert_eq!(
            list["result"]["resources"][0]["uri"],
            "berlivo-meeting://mtg-001"
        );
        let read = handle_request(&store, &json!({"jsonrpc":"2.0","id":9,"method":"resources/read","params":{"uri":"hex-meeting://mtg-001"}})).expect("resp");
        let text = read["result"]["contents"][0]["text"]
            .as_str()
            .expect("text");
        assert!(text.contains("# Release planning"));
        assert!(text.contains("**Speaker 2**"));
    }

    #[test]
    fn unknown_method_returns_jsonrpc_error() {
        let (_dir, store) = store();
        let resp = handle_request(&store, &json!({"jsonrpc":"2.0","id":10,"method":"nope"}))
            .expect("resp");
        assert_eq!(resp["error"]["code"], -32601);
    }

    #[test]
    fn missing_args_return_tool_error_not_crash() {
        let (_dir, store) = store();
        let resp = handle_request(&store, &json!({"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"get_transcript","arguments":{}}})).expect("resp");
        assert_eq!(resp["result"]["isError"], true);
    }
}
