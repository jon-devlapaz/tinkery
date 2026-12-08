//! Related: which pages of one garden are close in meaning, by a local embedding model.
//!
//! Promises: reads the garden and writes nothing. Each page's words, its addenda and its fetched
//! title go only to an embedding model served on this Mac's loopback address (Ollama's
//! `nomic-embed-text` by default); any other address refuses before anything is sent. No cloud model
//! is called. Similarity is a guess, never a fact.
//!
//! A link means two pages are about the same specific thing. Both must hold: each page is among
//! the other's two closest, and their similarity clears the bar. The bar is the average similarity
//! of all the garden's pairs plus one standard deviation, held between a floor and a ceiling: a
//! garden on one subject links only the pairs that stand out, and a small garden never asks more
//! than the ceiling. Pages that linked pages join form one group.
//!
//! Refuses: an address that is not loopback, and a model that does not answer or answers in a
//! form it cannot read.

use serde_json::{Value, json};
use std::{io::Write, process::Command, time::Duration};

pub(super) const MODEL: &str = "nomic-embed-text";
pub(super) const OLLAMA: &str = "http://127.0.0.1:11434";
/// A link always needs at least this cosine similarity: below it, unrelated short notes still match.
const FLOOR: f64 = 0.80;
/// A link never needs more than this, however alike the garden's pages are.
const CEILING: f64 = 0.85;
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

    let n = pages.len();
    let pairs: Vec<f64> = (0..n)
        .flat_map(|a| (a + 1..n).map(move |b| (a, b)))
        .map(|(a, b)| cosine(a, b))
        .collect();
    let mean = pairs.iter().sum::<f64>() / pairs.len() as f64;
    let spread =
        (pairs.iter().map(|s| (s - mean).powi(2)).sum::<f64>() / pairs.len() as f64).sqrt();
    let bar = (mean + spread).clamp(FLOOR, CEILING);
    let closest: Vec<Vec<usize>> = (0..n)
        .map(|a| {
            let mut near: Vec<usize> = (0..n).filter(|&b| b != a).collect();
            near.sort_by(|&x, &y| cosine(a, y).total_cmp(&cosine(a, x)));
            near.truncate(PER_PAGE);
            near
        })
        .collect();
    let lines: Vec<(usize, usize, f64)> = (0..n)
        .flat_map(|a| (a + 1..n).map(move |b| (a, b)))
        .filter(|&(a, b)| closest[a].contains(&b) && closest[b].contains(&a))
        .map(|(a, b)| (a, b, cosine(a, b)))
        .filter(|&(_, _, score)| score >= bar - 1e-9)
        .collect();
    // Groups: pages that lines join, two or more to a group.
    let mut group: Vec<usize> = (0..n).collect();
    fn root(group: &mut [usize], mut i: usize) -> usize {
        while group[i] != i {
            group[i] = group[group[i]];
            i = group[i];
        }
        i
    }
    for &(a, b, _) in &lines {
        let (ra, rb) = (root(&mut group, a), root(&mut group, b));
        group[ra] = rb;
    }
    let mut groups: Vec<(usize, Vec<String>)> = Vec::new();
    for (i, (name, _)) in pages.iter().enumerate() {
        let r = root(&mut group, i);
        match groups.iter_mut().find(|(key, _)| *key == r) {
            Some((_, members)) => members.push(name.clone()),
            None => groups.push((r, vec![name.clone()])),
        }
    }
    let groups: Vec<Vec<String>> = groups
        .into_iter()
        .map(|(_, members)| members)
        .filter(|members| members.len() >= 2)
        .collect();
    let lines: Vec<Value> = lines
        .into_iter()
        .map(|(a, b, score)| json!({"a": pages[a].0, "b": pages[b].0, "score": (score * 1000.0).round() / 1000.0}))
        .collect();
    Ok(
        json!({"model": MODEL, "bar": (bar * 1000.0).round() / 1000.0, "lines": lines, "groups": groups}),
    )
}
