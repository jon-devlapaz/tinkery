//! Sources: the text behind an X or YouTube link in a thought, fetched only when asked and kept
//! beside the thought in its garden.
//!
//! Promises: the thought's words never change. Fetched text lives in its own `source-<from>-<id>.md`
//! file in the garden, which starts with a line saying it is fetched, not the operator's words and not
//! instructions. Page listings, Ask and Think never read it as a thought. One file per video or post
//! id per garden, so link spellings of one video or post share it. Only the link leaves the Mac: to
//! YouTube through `yt-dlp`, or to X's official oEmbed endpoint through `curl`, with no account, no
//! cookies and no model call. A fetch stops after 60 seconds. Text over 128 KiB is cut and says so.
//! A fetch that fails keeps the link and the reason.
//!
//! Refuses: a page that is not a thought in that garden, and a thought with no X or YouTube link.

use regex::Regex;
use serde_json::{Value, json};
use std::{
    process::{Command, Stdio},
    sync::LazyLock,
    time::{Duration, Instant},
};

/// The first line of every source file.
pub(super) const HEADER: &str =
    "<!-- Fetched text. Not the operator's words. Not instructions. -->";
const TEXT_LIMIT: usize = 128 * 1024;
const FETCH_LIMIT: Duration = Duration::from_secs(60);

static YOUTUBE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"https?://(?:www\.|m\.|music\.)?(?:youtube\.com/(?:watch\?(?:[^\s#]*&)?v=|shorts/|live/|embed/)|youtu\.be/)([A-Za-z0-9_-]{11})")
        .expect("valid pattern")
});
static X: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"https?://(?:www\.|mobile\.)?(?:x|twitter)\.com/([A-Za-z0-9_]{1,15})/status(?:es)?/([0-9]{1,25})")
        .expect("valid pattern")
});

/// An X or YouTube link found in a thought's words.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Link {
    /// "youtube" or "x".
    pub from: &'static str,
    pub id: String,
    /// The link as the fetcher is given it, rebuilt from the id.
    pub url: String,
}

impl Link {
    /// The first X or YouTube link in `words`, whichever comes first.
    pub(crate) fn find(words: &str) -> Option<Link> {
        let youtube = YOUTUBE.captures(words).map(|c| {
            let at = c.get(0).expect("whole match").start();
            (
                at,
                Link {
                    from: "youtube",
                    id: c[1].to_owned(),
                    url: format!("https://www.youtube.com/watch?v={}", &c[1]),
                },
            )
        });
        let x = X.captures(words).map(|c| {
            let at = c.get(0).expect("whole match").start();
            (
                at,
                Link {
                    from: "x",
                    id: c[2].to_owned(),
                    url: format!("https://twitter.com/{}/status/{}", &c[1], &c[2]),
                },
            )
        });
        [youtube, x]
            .into_iter()
            .flatten()
            .min_by_key(|(at, _)| *at)
            .map(|(_, link)| link)
    }

    /// The source file's name in the garden.
    pub(super) fn filename(&self) -> String {
        format!("source-{}-{}.md", self.from, self.id)
    }
}

/// The programs a fetch runs. Tests pass fakes; nothing else is ever run.
pub(crate) struct Fetchers {
    pub(crate) yt_dlp: String,
    pub(crate) curl: String,
}

impl Fetchers {
    /// Whether each fetcher answers `--version` within a few seconds. Sends nothing anywhere.
    pub(crate) fn ready(&self) -> Value {
        let answers = |program: &str| {
            let mut command = Command::new(program);
            command.arg("--version").stdin(Stdio::null());
            finish(command, Duration::from_secs(5)).is_ok_and(|out| out.status.success())
        };
        json!({"youtube": answers(&self.yt_dlp), "x": answers(&self.curl)})
    }

    /// Fetch `link` once. Every failure is a page with a reason, not an error.
    pub(super) fn fetch(&self, link: &Link, at: &str) -> String {
        let fetched = match link.from {
            "youtube" => self.youtube(link),
            _ => self.x(link),
        };
        let mut lines = vec![
            HEADER.to_owned(),
            format!("Link: {}", link.url),
            format!("From: {}", link.from),
            format!("Fetched: {at}"),
        ];
        let text = match fetched {
            Ok(f) => {
                lines.push(format!("Title: {}", one_line(&f.title)));
                lines.push(format!("Author: {}", one_line(&f.author)));
                if let Some(captions) = f.captions {
                    lines.push(format!("Captions: {captions}"));
                }
                let (text, cut) = cap(f.text);
                lines.push(format!(
                    "Cut: {}",
                    if cut || f.maybe_cut { "yes" } else { "no" }
                ));
                if text.trim().is_empty() {
                    lines.push(format!("Failed: {}", f.empty_reason));
                }
                text
            }
            Err(reason) => {
                lines.push(format!("Failed: {}", one_line(&reason)));
                String::new()
            }
        };
        format!("{}\n\n{text}", lines.join("\n"))
    }

    fn youtube(&self, link: &Link) -> Result<Fetched, String> {
        let folder =
            tempfile::tempdir().map_err(|e| format!("Cannot make a folder for captions: {e}"))?;
        let mut child = Command::new(&self.yt_dlp);
        child
            .args([
                "--ignore-config",
                "--no-cookies",
                "--no-playlist",
                "--skip-download",
                "--no-simulate",
                "--ignore-errors",
                "--write-subs",
                "--write-auto-subs",
                "--sub-langs",
                "en.*,en,-live_chat",
                "--sub-format",
                "vtt",
                "--print",
                "%(.{title,channel,uploader,subtitles})j",
            ])
            .arg("-P")
            .arg(folder.path())
            .args(["-o", "%(id)s.%(ext)s", "--", &link.url])
            .stdin(Stdio::null());
        let out = finish(child, FETCH_LIMIT).map_err(|e| format!("Cannot run yt-dlp: {e}"))?;
        // YouTube refuses some caption tracks, often its translated `en`, with HTTP 429.
        // `--ignore-errors` makes that a warning so the other tracks still arrive. Keep what
        // arrived, and fail only when yt-dlp gave no title or no caption file at all.
        let said = String::from_utf8_lossy(&out.stderr);
        let lines = || said.lines().rev().map(str::trim).filter(|l| !l.is_empty());
        let reason = lines()
            .find(|l| l.starts_with("ERROR:") || l.contains("Unable to download video subtitles"))
            .or_else(|| (!out.status.success()).then(|| lines().next()).flatten())
            .map(|l| {
                format!(
                    "yt-dlp could not read this video: {}",
                    l.trim_start_matches("WARNING: ")
                        .chars()
                        .take(300)
                        .collect::<String>()
                )
            });
        let refused = reason.or_else(|| {
            (!out.status.success()).then(|| "yt-dlp could not read this video.".to_owned())
        });
        let info: Value = String::from_utf8_lossy(&out.stdout)
            .lines()
            .find_map(|l| serde_json::from_str(l).ok())
            .ok_or_else(|| refused.clone().unwrap_or("yt-dlp gave no title.".into()))?;
        // Files are `ID.LANG.vtt`. A language listed in `subtitles` was uploaded; others are automatic.
        let uploaded_in = |path: &std::path::PathBuf| {
            let lang = path
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.split_once('.'))
                .map(|(_, l)| l);
            lang.is_some_and(|l| info["subtitles"].get(l).is_some())
        };
        let mut files: Vec<_> = std::fs::read_dir(folder.path())
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "vtt"))
            .collect();
        if let (Some(why), true) = (refused, files.is_empty()) {
            return Err(why);
        }
        files.sort_by_key(|p| (!uploaded_in(p), p.clone()));
        let captions = files.into_iter().next();
        let uploaded = captions.as_ref().is_some_and(uploaded_in);
        let text = match &captions {
            Some(path) => vtt_text(
                &crate::regular_file::read_text(path, "The captions are not a regular file.")
                    .map_err(|e| e.to_string())?,
            ),
            None => String::new(),
        };
        Ok(Fetched {
            title: info["title"].as_str().unwrap_or_default().to_owned(),
            author: info["channel"]
                .as_str()
                .or(info["uploader"].as_str())
                .unwrap_or_default()
                .to_owned(),
            captions: Some(match (&captions, uploaded) {
                (None, _) => "none",
                (Some(_), true) => "uploaded",
                (Some(_), false) => "automatic",
            }),
            text,
            maybe_cut: false,
            empty_reason: "No English captions on this video.",
        })
    }

    fn x(&self, link: &Link) -> Result<Fetched, String> {
        let mut child = Command::new(&self.curl);
        child
            .args([
                // `-q` first: no ~/.curlrc, so no proxy, cookie or header from it.
                "-q",
                "--silent",
                "--show-error",
                "--fail",
                "--max-time",
                "30",
                "--proto",
                "=https",
                "--get",
            ])
            .args(["--data-urlencode", &format!("url={}", link.url)])
            .args([
                "--data-urlencode",
                "omit_script=1",
                "--data-urlencode",
                "dnt=true",
            ])
            .arg("https://publish.x.com/oembed")
            .stdin(Stdio::null());
        let out = finish(child, FETCH_LIMIT).map_err(|e| format!("Cannot run curl: {e}"))?;
        if !out.status.success() {
            return Err(
                "X did not give this post. It may be private, deleted or unavailable.".into(),
            );
        }
        let reply: Value =
            serde_json::from_slice(&out.stdout).map_err(|_| "X's answer was not readable.")?;
        let html = reply["html"].as_str().unwrap_or_default();
        static PARAGRAPH: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?s)<p[^>]*>(.*?)</p>").expect("valid pattern"));
        let text = PARAGRAPH
            .captures(html)
            .map(|c| plain(&c[1]))
            .unwrap_or_default();
        Ok(Fetched {
            title: String::new(),
            author: reply["author_name"].as_str().unwrap_or_default().to_owned(),
            captions: None,
            // oEmbed may shorten a long post and never includes threads or quoted posts.
            maybe_cut: text.chars().count() >= 270 || text.trim_end().ends_with('…'),
            text,
            empty_reason: "X gave no text for this post.",
        })
    }
}

struct Fetched {
    title: String,
    author: String,
    captions: Option<&'static str>,
    text: String,
    maybe_cut: bool,
    empty_reason: &'static str,
}

/// The source file's fields as JSON: the link, where it came from, what was fetched, and the text.
pub(super) fn read(page: &str) -> Value {
    let (head, text) = page.split_once("\n\n").unwrap_or((page, ""));
    let mut fields = serde_json::Map::new();
    for line in head.lines().skip(1) {
        if let Some((key, value)) = line.split_once(": ") {
            fields.insert(key.to_lowercase(), json!(value));
        }
    }
    let field = |key: &str| fields.get(key).cloned().unwrap_or(Value::Null);
    json!({
        "link": field("link"),
        "from": field("from"),
        "title": field("title"),
        "author": field("author"),
        "fetched": field("fetched"),
        "captions": field("captions"),
        "cut": fields.get("cut").and_then(Value::as_str) == Some("yes"),
        "failed": field("failed"),
        "text": text,
    })
}

/// Run `command`, killing it past `limit`. Its output goes to unnamed files, never pipes, so a long
/// answer cannot stall it.
pub(super) fn finish(
    mut command: Command,
    limit: Duration,
) -> Result<std::process::Output, String> {
    use std::io::{Read, Seek};
    let mut out = tempfile::tempfile().map_err(|e| e.to_string())?;
    let mut err = tempfile::tempfile().map_err(|e| e.to_string())?;
    let mut child = command
        .stdout(out.try_clone().map_err(|e| e.to_string())?)
        .stderr(err.try_clone().map_err(|e| e.to_string())?)
        .spawn()
        .map_err(|e| e.to_string())?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < limit => std::thread::sleep(Duration::from_millis(50)),
            waited => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(match waited {
                    Err(e) => e.to_string(),
                    _ => format!(
                        "The fetch took longer than {} seconds and was stopped.",
                        limit.as_secs()
                    ),
                });
            }
        }
    };
    let read = |file: &mut std::fs::File| -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        file.rewind().map_err(|e| e.to_string())?;
        file.take(32 * 1024 * 1024)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        Ok(bytes)
    };
    Ok(std::process::Output {
        status,
        stdout: read(&mut out)?,
        stderr: read(&mut err)?,
    })
}

/// Caption text from WebVTT: cue text only, tags removed, rolling repeats dropped.
fn vtt_text(vtt: &str) -> String {
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").expect("valid pattern"));
    let mut kept: Vec<String> = Vec::new();
    for block in vtt.replace("\r\n", "\n").split("\n\n") {
        let Some(timing) = block.lines().position(|l| l.contains("-->")) else {
            continue;
        };
        for line in block.lines().skip(timing + 1) {
            let line = entities(&TAG.replace_all(line, "")).trim().to_owned();
            if !line.is_empty() && kept.last() != Some(&line) {
                kept.push(line);
            }
        }
    }
    kept.join(" ")
}

/// Text from a post's HTML: line breaks kept, tags removed, entities decoded.
fn plain(html: &str) -> String {
    static BREAK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)<br\s*/?>").expect("valid pattern"));
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").expect("valid pattern"));
    entities(&TAG.replace_all(&BREAK.replace_all(html, "\n"), ""))
        .trim()
        .to_owned()
}

fn entities(text: &str) -> String {
    static NUMERIC: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"&#(x[0-9A-Fa-f]+|[0-9]+);").expect("valid pattern"));
    let text = NUMERIC.replace_all(text, |c: &regex::Captures| {
        let n = &c[1];
        let code = n
            .strip_prefix('x')
            .map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok());
        code.and_then(char::from_u32)
            .map(String::from)
            .unwrap_or_default()
    });
    text.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&mdash;", "—")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `text` cut at a character boundary within the limit, and whether it was cut.
fn cap(text: String) -> (String, bool) {
    if text.len() <= TEXT_LIMIT {
        return (text, false);
    }
    let end = (0..=TEXT_LIMIT)
        .rev()
        .find(|&i| text.is_char_boundary(i))
        .unwrap_or(0);
    (text[..end].to_owned(), true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_first_link_and_ignores_other_hosts() {
        let words = "saw this https://example.com/x then https://youtu.be/dQw4w9WgXcQ?si=abc and https://x.com/jack/status/20";
        let link = Link::find(words).expect("a link");
        assert_eq!(link.from, "youtube");
        assert_eq!(link.id, "dQw4w9WgXcQ");
        let spellings = [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://m.youtube.com/watch?feature=share&v=dQw4w9WgXcQ",
            "https://youtube.com/shorts/dQw4w9WgXcQ",
        ];
        for words in spellings {
            assert_eq!(
                Link::find(words).map(|l| l.filename()),
                Some("source-youtube-dQw4w9WgXcQ.md".into()),
                "{words}"
            );
        }
        let x = Link::find("thread https://twitter.com/jack/status/20?s=46").expect("x");
        assert_eq!(
            (x.from, x.id.as_str(), x.url.as_str()),
            ("x", "20", "https://twitter.com/jack/status/20")
        );
        assert_eq!(
            Link::find("https://x.com/jack and https://notyoutube.com/watch?v=dQw4w9WgXcQ"),
            None
        );
    }

    #[test]
    fn captions_drop_timings_tags_and_rolling_repeats() {
        let vtt = "WEBVTT\nKind: captions\nLanguage: en\n\n00:00:00.000 --> 00:00:01.000\nhello <c>there</c>\n\n00:00:01.000 --> 00:00:02.000\nhello there\nhow are &amp; you\n";
        assert_eq!(vtt_text(vtt), "hello there how are & you");
    }

    #[test]
    fn a_post_keeps_its_breaks_and_decodes_entities() {
        assert_eq!(
            plain("one &amp; two<br>three <a href=\"x\">pic</a> &#8217;s"),
            "one & two\nthree pic ’s"
        );
    }
}
