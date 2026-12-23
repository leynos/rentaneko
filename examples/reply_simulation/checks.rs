//! Check each client outcome against the persisted rows and completed request history.

use std::time::Duration;

use camino::Utf8Path;
use rentaneko::{ObservationSnapshot, Simulator};
use serde_json::json;
use tokio::time::timeout;

use super::{Case, Result, fixture::config, process::invoke, readback::check_rows};

pub(super) async fn exercise(binary: &Utf8Path, case: Case) -> Result<()> {
    let server = Simulator::start(config(case)).await?;
    let origin = server.base_uri();
    let result = invoke(binary, origin, case).await?;
    match case {
        Case::Preview => assert!(
            result.get("message").is_some() && result.get("reply").is_none(),
            "preview should contain only the composed message"
        ),
        Case::Refused => assert_eq!(
            result.get("write_state"),
            Some(&json!("unknown")),
            "refusal should leave outcome unknown"
        ),
        Case::Replay | Case::Inline => {
            assert_eq!(
                result.get("deduplicated"),
                Some(&json!(false)),
                "first submission unexpectedly deduplicated"
            );
            let replay = invoke(binary, origin, case).await?;
            assert_eq!(
                replay.get("deduplicated"),
                Some(&json!(true)),
                "replay failed to find the original reply"
            );
            assert_eq!(
                replay.pointer("/reply/comment_id"),
                result.pointer("/reply/comment_id"),
                "replay changed the ID"
            );
        }
        Case::Stored => assert_eq!(
            result.get("verified"),
            Some(&json!(true)),
            "stored reply was not recovered"
        ),
    }
    timeout(Duration::from_secs(10), check_rows(origin, case, &result)).await??;
    let trace = server.shutdown().await?;
    check_history(&trace, case);
    Ok(())
}

fn check_history(trace: &ObservationSnapshot, case: Case) {
    assert!(
        !trace.lost && !trace.requests.is_empty(),
        "incomplete evidence"
    );
    if matches!(case, Case::Refused | Case::Stored) {
        // One independent GET follows the client's own recovery search.
        let mut after = trace
            .requests
            .iter()
            .skip_while(|entry| entry.method != "POST")
            .skip(1);
        assert!(
            after
                .next()
                .is_some_and(|event| event.method == "GET" && event.route.ends_with("/comments")),
            "missing client recovery search"
        );
        assert!(after.next().is_some(), "missing independent observation");
    }
    let writes: Vec<_> = trace
        .requests
        .iter()
        .filter(|entry| entry.method == "POST")
        .map(|entry| entry.status)
        .collect();
    let expected: &[u16] = match case {
        Case::Preview => &[],
        Case::Refused | Case::Stored => &[503],
        Case::Replay | Case::Inline => &[201],
    };
    assert_eq!(writes, expected, "{case:?} POST history");
}
