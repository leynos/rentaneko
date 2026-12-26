//! Seed the issue page, nested review thread, identities and delivery faults.

use rentaneko::SimulatorConfig;
use serde_json::{Value, json};

use super::{Case, ISSUE, NOW, TOKEN};

fn comment(id: u64) -> Value {
    json!({
        "owner":"acme", "repo":"widgets", "number":123, "id":id,
        "author":{"id":8,"login":"mona","type":"User"}, "body":"Review",
        "createdAt":"2026-01-01T00:00:00Z", "updatedAt":"2026-01-01T00:00:00Z"
    })
}

pub(super) fn config(case: Case) -> SimulatorConfig {
    let mut nested = comment(5002);
    if let Value::Object(fields) = &mut nested {
        fields.insert("inReplyToId".into(), json!(5001));
    }
    let fault = match case {
        Case::Refused => Some(("before", ISSUE)),
        Case::Stored => Some(("after", ISSUE)),
        // Reject a direct POST to the nested comment even if Core would
        // otherwise normalize that target to the root.
        Case::Inline => Some((
            "before",
            "/repos/acme/widgets/pulls/123/comments/5002/replies",
        )),
        _ => None,
    };
    let faults: Vec<_> = fault
        .into_iter()
        .map(|(phase, path)| {
            json!({
                "phase":phase,"method":"POST","path":path,"times":1,"status":503
            })
        })
        .collect();
    // Fill exactly one page so losing the next link would duplicate the write.
    let rows: Vec<_> = (4002..4102).map(comment).collect();
    SimulatorConfig {
        initial_state: json!({
            "users":[{"id":8,"login":"mona","organizations":[]},{"id":7,"login":"writer","organizations":[]}],
            "organizations":[{"login":"acme"}],
            "installations":[{"id":2000,"account":"acme","app_id":1}],
            "repositories":[{"owner":"acme","name":"widgets"}],
            "branches":[{"owner":"acme","repo":"widgets","name":"main"}],
            "blobs":[],
            "issues":[{"owner":"acme","repo":"widgets","number":123,
                "title":"Fixture title","body":"Fixture body"}],
            "pullRequests":[{"owner":"acme","repo":"widgets","number":123,"title":"Test",
                "head":{"ref":"topic","sha":"a".repeat(40)},
                "base":{"ref":"main","sha":"b".repeat(40)}}]
        }),
        comments: json!({
            "canonicalOwnership":true,"issueComments":rows, "reviewComments":[comment(5001),nested],
            "bearerUsers":[{"token":TOKEN,"login":"writer"}],
            "faults":faults, "now":NOW
        }),
    }
}
