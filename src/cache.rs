// How much the talk of an agent holds, and how long the provider still has it in its cache: a call after that reads all of it anew, at
// the full price. Both stand in the agent's own record at its last call, of which only the end is read, and there only numbers and times.
use crate::agents::Session;
use crate::clock;
use crate::index;
use serde_json::Value;
use std::io::{Read, Seek, SeekFrom};

pub struct Talk {
    pub tokens: i64,
    /// The second at which its cache ends. None if the record does not say it, as with Codex.
    until: Option<i64>,
}

impl Talk {
    /// The minutes that its cache still lasts, 0 for a cold one.
    pub fn minutes(&self) -> Option<i64> {
        self.until.map(|t| ((t - clock::epoch()).max(0) + 59) / 60)
    }

    /// `320k`
    pub fn size(&self) -> String {
        format!("{}k", (self.tokens + 500) / 1000)
    }

    /// `320k, cache 14 min`, `320k, cold`, or the size alone.
    pub fn said(&self) -> String {
        let size = self.size();
        match self.minutes() {
            Some(0) => size + ", cold",
            Some(m) => format!("{size}, cache {m} min"),
            None => size,
        }
    }
}

/// None before the first call, and where the record does not say it.
pub fn of(agent: &str, store: &str, id: &str, cwd: &str) -> Option<Talk> {
    let of_line = match agent {
        "claude" => claude,
        "codex" => codex,
        "copilot" => copilot,
        _ => return None,
    };
    if id.is_empty() {
        return None;
    }
    let s = Session { agent: agent.into(), id: id.into(), resume: String::new(), store: store.into(), name: String::new() };
    // The records of Claude Code lie in hundreds of folders, and its name for the one it works in is mostly the right one.
    let here = format!("{store}/projects/{}/{id}.jsonl", cwd.replace(|c: char| !c.is_ascii_alphanumeric(), "-"));
    let path = match agent {
        "copilot" => s.copilot_log(),
        "claude" if std::path::Path::new(&here).exists() => here,
        _ => s.transcripts().into_iter().max_by_key(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok())?,
    };
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    // The last call is a few lines from the end, but one of them can hold a whole file that was read.
    [1 << 16, 1 << 20].into_iter().find_map(|most| {
        let mut end = Vec::new();
        file.seek(SeekFrom::Start(len.saturating_sub(most))).and_then(|_| file.read_to_end(&mut end)).ok()?;
        end.rsplit(|b| *b == b'\n').filter_map(|l| serde_json::from_slice(l).ok()).find_map(|v| of_line(&v))
    })
}

fn claude(v: &Value) -> Option<Talk> {
    // What a compaction leaves is a new text, which no cache has.
    if v["subtype"] == "compact_boundary" {
        return Some(Talk { tokens: v["compactMetadata"]["postTokens"].as_i64()?, until: Some(0) });
    }
    let used = &v["message"]["usage"];
    let tokens = ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens", "output_tokens"].iter().filter_map(|k| used[k].as_i64()).sum();
    // A subagent has a talk of its own, and an error that Claude Code writes as an answer used nothing.
    if v["type"] != "assistant" || v["isSidechain"] == true || tokens == 0 {
        return None;
    }
    let wrote = |k: &str| used["cache_creation"][k].as_i64().unwrap_or(0) > 0;
    let lasts = if wrote("ephemeral_5m_input_tokens") && !wrote("ephemeral_1h_input_tokens") { 300 } else { 3600 };
    Some(Talk { tokens, until: index::seconds(v["timestamp"].as_str()?).map(|t| t + lasts) })
}

fn codex(v: &Value) -> Option<Talk> {
    let tokens = v["payload"]["info"]["last_token_usage"]["total_tokens"].as_i64().filter(|_| v["payload"]["type"] == "token_count")?;
    Some(Talk { tokens, until: None })
}

/// A call of a subagent has its `agentId`.
fn copilot(v: &Value) -> Option<Talk> {
    let (used, of) = (&v["data"]["usage"], &v["data"]);
    match v["type"].as_str()? {
        "session.compaction_complete" if of["success"] == true => Some(Talk { tokens: of["postCompactionTokens"].as_i64()?, until: Some(0) }),
        "session.usage_record" if v["agentId"].is_null() => Some(Talk { tokens: used["inputTokens"].as_i64()? + used["outputTokens"].as_i64().unwrap_or(0), until: used["cacheExpiresAt"].as_str().and_then(index::seconds) }),
        _ => None,
    }
}
