//! Pair model failure cases with their checks; each saved check and the review keep its case verbatim.

use crate::seed_me::ledger::CompletionReview;
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Review {
    contradictions: Vec<String>,
    decided: Vec<String>,
    done: Vec<String>,
    failure_cases: Option<Vec<String>>,
}

/// Pair each check's case with its statement and keep it on the check; strictly accept older
/// ordered cases, never both formats.
pub(super) fn decode(value: Value, checks: &mut [Value]) -> Result<Box<CompletionReview>, String> {
    let cases: Vec<_> = checks
        .iter_mut()
        .map(|check| check.as_object_mut().and_then(|c| c.remove("failure_case")))
        .collect();
    let attached = cases.iter().any(Option::is_some);
    if attached && value.get("failure_cases").is_some() {
        return Err("Put failure_case on each check, not also in review.failure_cases. No cases were combined or discarded.".into());
    }
    let wire: Review = serde_json::from_value(value).map_err(|_| {
        concat!(
            "The Tink draft reply needs a typed completion review: contradictions, decided and done. ",
            "Put failure_case on each check. Legacy failure_cases must be a list of strings in check order, not statement/case objects. Retry the step."
        ).to_owned()
    })?;
    let cases = match wire.failure_cases {
        Some(cases) => cases,
        None => {
            let cases: Vec<_> = cases
                .into_iter()
                .map(|case| {
                    case.and_then(|c| c.as_str().map(str::to_owned))
                        .filter(|c| !c.trim().is_empty())
                })
                .collect();
            // Name every check at once: a retry told one gap at a time fixes it and drops
            // another (2026-12-03 Haiku pilot: 8 drafts lost, one field each).
            let gaps: Vec<_> = (1..=cases.len())
                .filter(|i| cases[i - 1].is_none())
                .collect();
            if !gaps.is_empty() {
                return Err(format!(
                    "{} {} a non-empty failure_case string describing what must not pass it.",
                    numbered("Check", &gaps),
                    if gaps.len() == 1 { "needs" } else { "need" }
                ));
            }
            cases.into_iter().flatten().collect()
        }
    };
    let failure_cases = CompletionReview::pair_cases(cases, &Value::Array(checks.to_vec()).into())?;
    for (check, failure) in checks.iter_mut().zip(&failure_cases) {
        if let Some(check) = check.as_object_mut() {
            check.insert("failure_case".into(), failure.case.clone().into());
        }
    }
    Ok(Box::new(CompletionReview {
        contradictions: wire.contradictions,
        decided: wire.decided,
        done: wire.done,
        failure_cases,
    }))
}

/// "Check 2" or "Checks 2, 3 and 5", for a refusal that names every gap.
pub(crate) fn numbered(noun: &str, numbers: &[usize]) -> String {
    let n: Vec<_> = numbers.iter().map(usize::to_string).collect();
    match n.as_slice() {
        [one] => format!("{noun} {one}"),
        [rest @ .., last] => format!("{noun}s {} and {last}", rest.join(", ")),
        [] => String::new(),
    }
}
