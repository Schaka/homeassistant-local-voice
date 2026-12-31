//! What the proxy reads and rewrites in the bodies of chat requests and replies:
//! the text and the tool calls of a reply, and the changes to a request before
//! it goes to llama-server. Pure functions of the bytes.

use bytes::Bytes;
use serde_json::{Value, json};

use crate::defer::ToolCall;

/// What one server-sent event carries.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct EventInfo {
    /// Text for the user. Thinking is not text.
    pub(crate) text: bool,
    pub(crate) tool_call: bool,
    pub(crate) finish: bool,
    /// The tool call deltas of the event.
    pub(crate) calls: Vec<CallDelta>,
}

/// One part of a streamed tool call. The first part of a call has its ID and
/// name, the next parts add to its arguments.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct CallDelta {
    pub(crate) index: usize,
    pub(crate) id: Option<String>,
    pub(crate) name: Option<String>,
    pub(crate) arguments: String,
}

pub(crate) fn add_call_delta(calls: &mut Vec<ToolCall>, delta: CallDelta) {
    while calls.len() <= delta.index {
        calls.push(ToolCall::default());
    }
    let Some(call) = calls.get_mut(delta.index) else {
        return;
    };
    if let Some(id) = delta.id {
        call.id = id;
    }
    if let Some(name) = delta.name {
        call.name.push_str(&name);
    }
    call.arguments.push_str(&delta.arguments);
}

/// The tool calls of a complete chat reply (not streamed).
pub(crate) fn reply_calls(body: &[u8]) -> Vec<ToolCall> {
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return Vec::new();
    };
    v.pointer("/choices/0/message/tool_calls")
        .and_then(Value::as_array)
        .map(|calls| {
            calls
                .iter()
                .map(|c| ToolCall {
                    id: c["id"].as_str().unwrap_or_default().to_owned(),
                    name: c.pointer("/function/name").and_then(Value::as_str).unwrap_or_default().to_owned(),
                    arguments: c.pointer("/function/arguments").and_then(Value::as_str).unwrap_or_default().to_owned(),
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn classify(event: &[u8]) -> EventInfo {
    let mut info = EventInfo::default();
    for line in event.split(|b| *b == b'\n') {
        let Some(data) = line.strip_prefix(b"data:") else {
            continue;
        };
        let Ok(v) = serde_json::from_slice::<Value>(data.trim_ascii()) else {
            continue;
        };
        let Some(choice) = v.pointer("/choices/0") else {
            continue;
        };
        let delta = &choice["delta"];
        info.text |= delta["content"].as_str().is_some_and(|s| !s.trim().is_empty());
        info.tool_call |= delta["tool_calls"].as_array().is_some_and(|a| !a.is_empty());
        info.finish |= !choice["finish_reason"].is_null();
        for c in delta["tool_calls"].as_array().into_iter().flatten() {
            info.calls.push(CallDelta {
                index: c["index"].as_u64().and_then(|i| usize::try_from(i).ok()).unwrap_or(0),
                id: c["id"].as_str().map(str::to_owned),
                name: c.pointer("/function/name").and_then(Value::as_str).map(str::to_owned),
                arguments: c.pointer("/function/arguments").and_then(Value::as_str).unwrap_or_default().to_owned(),
            });
        }
    }
    info
}

/// `true` for a complete chat reply (not streamed) without text and tool call.
pub(crate) fn reply_is_empty(body: &[u8]) -> bool {
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return false;
    };
    let Some(choice) = v.pointer("/choices/0") else {
        return false;
    };
    let message = &choice["message"];
    message["content"].as_str().is_none_or(|s| s.trim().is_empty()) && message["tool_calls"].as_array().is_none_or(Vec::is_empty)
}

/// Splits `text` in front of the first `mark`. `None` if that one does not start
/// a line, because it is then a part of a sentence.
fn split_at_line_start<'a>(text: &'a str, mark: &str) -> Option<(&'a str, &'a str)> {
    let at = text.find(mark)?;
    let (before, after) = text.split_at_checked(at)?;
    (before.is_empty() || before.ends_with('\n')).then_some((before, after))
}

/// The request body with `chat_template_kwargs.enable_thinking` off. `None`
/// if the body is no JSON object, or thinking is off already.
pub(crate) fn without_thinking(body: &[u8]) -> Option<Bytes> {
    let mut v: Value = serde_json::from_slice(body).ok()?;
    let kwargs = v.as_object_mut()?.entry("chat_template_kwargs").or_insert_with(|| json!({})).as_object_mut()?;
    if kwargs.get("enable_thinking") == Some(&Value::Bool(false)) {
        return None;
    }
    kwargs.insert("enable_thinking".into(), Value::Bool(false));
    serde_json::to_vec(&v).ok().map(Bytes::from)
}

/// Home Assistant writes "You are in area X (floor Y) and all generic
/// commands ... should target this area." into the system message, before the
/// tools. That line differs for each satellite, so the cached prefix (about
/// 7,000 tokens, 17 to 30 s of prefill on the CPU) would hold for one satellite
/// only. This moves the line to the front of the last user message. The system
/// message and the tools are then the same for every satellite. `None` if the
/// body has no such line, so the request goes on unchanged.
pub(crate) fn area_to_user_message(body: &[u8]) -> Option<Bytes> {
    const MARK: &str = "You are in area ";
    let mut v: Value = serde_json::from_slice(body).ok()?;
    let messages = v.get_mut("messages")?.as_array_mut()?;
    // Cut the line out of the system message.
    let mut line = None;
    for m in messages.iter_mut().filter(|m| m["role"] == "system") {
        let Some(text) = m["content"].as_str() else {
            continue;
        };
        let Some((before, after)) = split_at_line_start(text, MARK) else {
            continue;
        };
        let (found, rest) = after.split_once('\n').unwrap_or((after, ""));
        line = Some(found.trim_end().to_owned());
        let content = format!("{before}{rest}");
        if let Some(object) = m.as_object_mut() {
            object.insert("content".to_owned(), Value::String(content));
        }
        break;
    }
    let line = line?;
    // Put it in front of the last user message. Without a user message, the request stays as sent.
    let user = messages.iter_mut().rev().find(|m| m["role"] == "user")?;
    let text = user.get("content")?.as_str()?.to_owned();
    user.as_object_mut()?.insert("content".to_owned(), Value::String(format!("({line})\n{text}")));
    serde_json::to_vec(&v).ok().map(Bytes::from)
}
