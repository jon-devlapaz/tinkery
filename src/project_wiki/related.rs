//! Related: which pages of one garden are close in meaning, by a local embedding model.
//!
//! Promises: reads the garden and writes nothing. Each page's words, its addenda and its fetched
//! title go only to an embedding model served on this Mac's loopback address (Ollama's
//! `nomic-embed-text` by default); any other address refuses before anything is sent. No cloud model
//! is called. Each page links to at most its two closest pages, and only above a fixed similarity.
//! Two pages that are each among the other's two closest join one group, so a group is relative to
//! its garden: a garden on one subject still splits into its threads. Similarity is a guess, never a fact.
//!
//! Refuses: an address that is not loopback, and a model that does not answer or answers in a
//! form it cannot read.

use serde_json::{Value, json};
use std::{io::Write, process::Command, time::Duration};

pub(super) const MODEL: &str = "nomic-embed-text";
pub(super) const OLLAMA: &str = "http://127.0.0.1:11434";
/// A link needs at least this cosine similarity.
const LINE: f64 = 0.62;
const PER_PAGE: usize = 2;
const TEXT: usize = 2000;

/// The lines and groups for `pages` (each a name and its text), from the model at `url`.
pub(super) fn related(curl: &str, url: &str, pages: &[(String, String)]) -> Result<Value, String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or("Tinkery uses only a model on this Mac. Nothing was sent.")?;
    let authority = rest.split('/').next().unwrap_or_default();
    let (host, port) = match authority.strip_prefix("[::1]") {
        Some(port) => ("[::1]", port),
        None => authority.split_at(authority.find(':').unwrap_or(authority.len())),
    };
    let port_ok = port.is_empty()
        || port
            .strip_prefix(':')
            .is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    if !matches!(host, "127.0.0.1" | "localhost" | "[::1]") || !port_ok {
        return Err("Tinkery uses only a model on this Mac. Nothing was sent.".into());
    }
    if pages.len() < 2 {
        return Ok(json!({"model": MODEL, "lines": [], "groups": []}));
    }
    let input: Vec<String> = pages
        .iter()
        .map(|(_, text)| {
            let end = (0..=TEXT.min(text.len()))
                .rev()
                .find(|&i| text.is_char_boundary(i))
                .unwrap_or(0);
            format!("clustering: {}", &text[..end])
        })
        .collect();
    let mut body = tempfile::NamedTempFile::new().map_err(|e| e.to_string())?;
    body.write_all(
        json!({"model": MODEL, "input": input})
            .to_string()
            .as_bytes(),
    )
    .map_err(|e| e.to_string())?;
    let mut command = Command::new(curl);
    command
        .args([
            "-q",
            "--noproxy",
            "*",
            "--silent",
            "--show-error",
            "--fail",
            "--max-time",
            "60",
        ])
        .args([
            "--header",
            "content-type: application/json",
            "--data-binary",
        ])
        .arg(format!("@{}", body.path().display()))
        .arg(format!("{}/api/embed", url.trim_end_matches('/')))
        .stdin(std::process::Stdio::null());
    let out = super::source::finish(command, Duration::from_secs(70))
        .map_err(|e| format!("The local model did not answer: {e}"))?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "The local model did not answer. Is Ollama running with {MODEL}? {}",
            said.trim()
        ));
    }
    let reply: Value = serde_json::from_slice(&out.stdout)
        .map_err(|_| "The local model answered in a form Tinkery cannot read.")?;
    let vectors: Vec<Vec<f64>> = reply["embeddings"]
        .as_array()
        .ok_or("The local model gave no embeddings.")?
        .iter()
        .map(|v| {
            v.as_array()
                .map(|n| n.iter().filter_map(Value::as_f64).collect())
                .unwrap_or_default()
        })
        .collect();
    if vectors.len() != pages.len() || vectors.iter().any(Vec::is_empty) {
        return Err("The local model gave the wrong number of embeddings.".into());
    }
    let unit: Vec<Vec<f64>> = vectors
        .into_iter()
        .map(|v| {
            let norm = v
                .iter()
                .map(|x| x * x)
                .sum::<f64>()
                .sqrt()
                .max(f64::EPSILON);
            v.into_iter().map(|x| x / norm).collect()
        })
        .collect();
    let cosine = |a: usize, b: usize| {
        unit[a]
            .iter()
            .zip(&unit[b])
            .map(|(x, y)| x * y)
            .sum::<f64>()
    };

    let mut lines: Vec<(usize, usize, f64)> = Vec::new();
    let mut closest: Vec<Vec<usize>> = Vec::new();
    for a in 0..pages.len() {
        let mut near: Vec<(usize, f64)> = (0..pages.len())
            .filter(|&b| b != a)
            .map(|b| (b, cosine(a, b)))
            .filter(|&(_, score)| score >= LINE)
            .collect();
        near.sort_by(|x, y| y.1.total_cmp(&x.1));
        near.truncate(PER_PAGE);
        closest.push(near.iter().map(|&(b, _)| b).collect());
        for (b, score) in near {
            let pair = (a.min(b), a.max(b));
            if !lines.iter().any(|&(x, y, _)| (x, y) == pair) {
                lines.push((pair.0, pair.1, score));
            }
        }
    }
    // Groups: pages joined where each is among the other's closest, two or more to a group.
    let mut group: Vec<usize> = (0..pages.len()).collect();
    fn root(group: &mut [usize], mut i: usize) -> usize {
        while group[i] != i {
            group[i] = group[group[i]];
            i = group[i];
        }
        i
    }
    for &(a, b, _) in &lines {
        if closest[a].contains(&b) && closest[b].contains(&a) {
            let (ra, rb) = (root(&mut group, a), root(&mut group, b));
            group[ra] = rb;
        }
    }
    let mut groups: Vec<Vec<String>> = Vec::new();
    let mut seen: Vec<usize> = Vec::new();
    for i in 0..pages.len() {
        let r = root(&mut group, i);
        let members: Vec<String> = (0..pages.len())
            .filter(|&j| root(&mut group.clone(), j) == r)
            .map(|j| pages[j].0.clone())
            .collect();
        if members.len() >= 2 && !seen.contains(&r) {
            seen.push(r);
            groups.push(members);
        }
    }
    let lines: Vec<Value> = lines
        .into_iter()
        .map(|(a, b, score)| json!({"a": pages[a].0, "b": pages[b].0, "score": (score * 1000.0).round() / 1000.0}))
        .collect();
    Ok(json!({"model": MODEL, "lines": lines, "groups": groups}))
}
