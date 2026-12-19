//! Message history → provider wire format with tool calls and results (spec §10.4.2–5).
//! Thinking blocks and provider metadata (Anthropic signatures, Gemini thoughtSignature,
//! OpenAI-compat `extra_content`) go back byte for byte.
use super::types::*;
use serde_json::{json, Value};

pub fn openai_tools(tools: &[ToolDef]) -> Value {
    json!(tools.iter().map(|t| json!({"type":"function","function":{"name": t.name, "description": t.description, "parameters": t.parameters}})).collect::<Vec<_>>())
}

/// Gemini accepts an OpenAPI subset: drop `additionalProperties` and length keywords.
pub fn gemini_schema(v: &Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(m.iter().filter(|(k, _)| !matches!(k.as_str(), "additionalProperties" | "maxLength" | "minLength" | "$schema"))
            .map(|(k, v)| (k.clone(), gemini_schema(v))).collect()),
        Value::Array(a) => Value::Array(a.iter().map(gemini_schema).collect()),
        o => o.clone(),
    }
}

pub fn anthropic_messages(msgs: &[Message]) -> Vec<Value> {
    let mut out: Vec<Value> = vec![];
    for m in msgs.iter().filter(|m| m.role != Role::System) {
        let role = if m.role == Role::Assistant { "assistant" } else { "user" };
        let mut content: Vec<Value> = vec![];
        for p in &m.parts {
            match p {
                Part::Text(t) if !t.is_empty() => content.push(json!({"type":"text","text": t})),
                Part::Text(_) => {}
                Part::Thinking { provider_meta, .. } => if m.role == Role::Assistant && provider_meta.is_object() { content.push(provider_meta.clone()); },
                Part::ToolCall { id, name, args, .. } => content.push(json!({"type":"tool_use","id": id,"name": name,"input": if args.is_object() { args.clone() } else { json!({}) }})),
                Part::ToolResult { call_id, content: c, is_error, .. } => content.push(json!({"type":"tool_result","tool_use_id": call_id,"content": c,"is_error": is_error})),
            }
        }
        if content.is_empty() { content.push(json!({"type":"text","text":"(empty)"})); }
        // merge consecutive same-role messages (tool results followed by a steer message)
        if let Some(last) = out.last_mut() { if last["role"] == role { last["content"].as_array_mut().unwrap().extend(content); continue; } }
        out.push(json!({"role": role, "content": content}));
    }
    out
}

/// OpenAI chat completions (`ollama=false`) or Ollama /api/chat (`ollama=true`).
pub fn openai_messages(msgs: &[Message], ollama: bool) -> Vec<Value> {
    let mut out = vec![];
    for m in msgs {
        let role = match m.role { Role::System => "system", Role::User => "user", Role::Assistant => "assistant", Role::Tool => "tool" };
        let text = m.joined_text();
        let calls: Vec<Value> = m.parts.iter().filter_map(|p| if let Part::ToolCall { id, name, args, provider_meta } = p {
            if ollama { Some(json!({"function":{"name": name,"arguments": args}})) }
            else {
                let mut c = json!({"id": id,"type":"function","function":{"name": name,"arguments": if let Value::String(s) = args { s.clone() } else { args.to_string() }}});
                if let Some(x) = provider_meta.as_ref().and_then(|v| v.get("extra_content")) { c["extra_content"] = x.clone(); }
                Some(c)
            }
        } else { None }).collect();
        let results: Vec<&Part> = m.parts.iter().filter(|p| matches!(p, Part::ToolResult { .. })).collect();
        if !results.is_empty() {
            for r in results { if let Part::ToolResult { call_id, name, content, .. } = r {
                out.push(if ollama { json!({"role":"tool","content": content,"tool_name": name}) } else { json!({"role":"tool","tool_call_id": call_id,"content": content}) });
            } }
            if !text.is_empty() { out.push(json!({"role":"user","content": text})); }
            continue;
        }
        let mut v = json!({"role": role, "content": if text.is_empty() && !calls.is_empty() && !ollama { Value::Null } else { json!(text) }});
        if !calls.is_empty() { v["tool_calls"] = json!(calls); }
        out.push(v);
    }
    out
}

pub fn gemini_contents(msgs: &[Message]) -> Vec<Value> {
    let mut out: Vec<Value> = vec![];
    for m in msgs.iter().filter(|m| m.role != Role::System) {
        let role = if m.role == Role::Assistant { "model" } else { "user" };
        let mut parts: Vec<Value> = vec![];
        for p in &m.parts {
            match p {
                Part::Text(t) if !t.is_empty() => parts.push(json!({"text": t})),
                Part::Text(_) | Part::Thinking { .. } => {}
                Part::ToolCall { name, args, provider_meta, id } => {
                    // the received part, thoughtSignature included, goes back verbatim
                    if let Some(raw) = provider_meta.as_ref().and_then(|v| v.get("gemini_part")) { parts.push(raw.clone()); }
                    else { let mut fc = json!({"name": name, "args": args}); if !id.starts_with("call_") { fc["id"] = json!(id); } parts.push(json!({"functionCall": fc})); }
                }
                Part::ToolResult { call_id, name, content, is_error } => {
                    let mut fr = json!({"name": name, "response": if *is_error { json!({"error": content}) } else { json!({"content": content}) }});
                    if !call_id.starts_with("call_") { fr["id"] = json!(call_id); }
                    parts.push(json!({"functionResponse": fr}));
                }
            }
        }
        if parts.is_empty() { parts.push(json!({"text":"(empty)"})); }
        if let Some(last) = out.last_mut() { if last["role"] == role { last["parts"].as_array_mut().unwrap().extend(parts); continue; } }
        out.push(json!({"role": role, "parts": parts}));
    }
    out
}
