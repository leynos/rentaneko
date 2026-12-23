//! Verify persisted comments and the fixture clock independently through Octocrab.

use chrono::DateTime;
use octocrab::Octocrab;
use serde_json::{Value, json};

use super::{Case, ISSUE, NOW, REVIEW, Result, TRACKING};

async fn read_page(
    origin: &str,
    case: Case,
) -> Result<(Vec<Value>, DateTime<chrono::FixedOffset>)> {
    let client = Octocrab::builder().base_uri(origin)?.build()?;
    let (route, page) = if case == Case::Inline {
        (REVIEW, 1)
    } else {
        (ISSUE, 2)
    };
    let response = client
        ._get(format!("{route}?per_page=100&page={page}"))
        .await?;
    assert_eq!(
        response.status(),
        http::StatusCode::OK,
        "independent list failed"
    );
    let date = response
        .headers()
        .get(http::header::DATE)
        .ok_or("missing Date")?;
    let clock = DateTime::parse_from_rfc2822(date.to_str()?)?;
    assert_eq!(
        clock,
        DateTime::parse_from_rfc3339(NOW)?,
        "unexpected server clock"
    );
    let rows: Vec<Value> = serde_json::from_str(&client.body_to_string(response).await?)?;
    Ok((rows, clock))
}

pub(super) async fn check_rows(origin: &str, case: Case, result: &Value) -> Result<()> {
    let (rows, clock) = read_page(origin, case).await?;
    let mut matches = rows.iter().filter(|row| {
        row.get("body")
            .and_then(Value::as_str)
            .is_some_and(|body| body.contains(TRACKING))
    });
    if matches!(case, Case::Refused | Case::Preview) {
        assert!(rows.is_empty(), "{case:?} unexpectedly changed storage");
        return Ok(());
    }
    let stored = matches.next().ok_or("missing tracked reply")?;
    assert!(matches.next().is_none(), "duplicate tracked reply");
    for field in ["created_at", "updated_at"] {
        let timestamp = stored
            .get(field)
            .and_then(Value::as_str)
            .ok_or("missing write timestamp")?;
        assert_eq!(
            DateTime::parse_from_rfc3339(timestamp)?,
            clock,
            "{field} differs from HTTP Date"
        );
    }
    let id = stored
        .get("id")
        .and_then(Value::as_u64)
        .ok_or("missing row ID")?;
    assert_eq!(
        result.pointer("/reply/comment_id"),
        Some(&json!(id.to_string())),
        "client reported the wrong stored ID"
    );
    assert_eq!(
        stored.pointer("/user/login"),
        Some(&json!("writer")),
        "unexpected posting identity"
    );
    if case == Case::Inline {
        assert_eq!(
            stored.get("in_reply_to_id"),
            Some(&json!(5001)),
            "reply was not attached to the root"
        );
    }
    Ok(())
}
