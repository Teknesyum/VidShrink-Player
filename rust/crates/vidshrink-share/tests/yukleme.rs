use std::fmt::Debug;
use std::path::Path;
use std::time::Duration;

use jiff::Timestamp;
use serde_json::{Value, json};
use vidshrink_core::share_targets::{ShareTarget, ShareTargetTable};
use vidshrink_share::{
    Diagnosis, ErrorKind, Failure, Step, check_size, classify_error, classify_response, confirm,
    delete_unsupported, first_url, fixed_expiry, health_status, id_from_url, media_type,
    retention_days, retry_after, retryable,
};

fn named<T: Copy + Debug>(name: &str, options: &[T]) -> T {
    options
        .iter()
        .copied()
        .find(|value| format!("{value:?}") == name)
        .unwrap()
}

const STEPS: &[Step] = &[
    Step::Prepare,
    Step::Init,
    Step::Upload,
    Step::Confirm,
    Step::Probe,
    Step::Delete,
];
const FAILURES: &[Failure] = &[
    Failure::NotAuthorized,
    Failure::TokenExpired,
    Failure::QuotaExceeded,
    Failure::FileTooLarge,
    Failure::RateLimited,
    Failure::NetworkFailure,
    Failure::LocalDiskFull,
    Failure::FileUnreadable,
    Failure::Cancelled,
    Failure::ServiceError,
    Failure::Unknown,
];
const ERRORS: &[ErrorKind] = &[
    ErrorKind::Cancelled,
    ErrorKind::Dns,
    ErrorKind::Connect,
    ErrorKind::Unreachable,
    ErrorKind::FileMissing,
    ErrorKind::FileLocked,
    ErrorKind::DiskFull,
    ErrorKind::Dropped,
    ErrorKind::Unexpected,
];

fn diagnosis(value: Diagnosis) -> Value {
    json!({
        "failure":format!("{:?}",value.failure), "key":value.key, "args":value.args,
        "retry":value.retry_after.map(|d| d.as_secs()), "suggestedTargetId":value.suggested_target_id, "step":format!("{:?}", value.step)
    })
}

fn equivalent(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(a), Value::Number(b)) if a.is_f64() || b.is_f64() => {
            a.as_f64() == b.as_f64()
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| equivalent(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(key, v)| b.get(key).is_some_and(|other| equivalent(v, other)))
        }
        _ => left == right,
    }
}

#[test]
fn csharp_yukleme_kararlari() {
    let table = ShareTargetTable::fallback();
    let target = table.find("uguu.se").unwrap();
    let storage = table.default_target().unwrap();
    let now: Timestamp = "2027-01-01T00:00:00Z".parse().unwrap();
    let unrestricted = ShareTarget::default();
    let mut count = 0;
    for (index, line) in include_str!("veri/yukleme.jsonl").lines().enumerate() {
        let row: Value = serde_json::from_str(line).unwrap();
        let input = &row["girdi"];
        let name = |key: &str| input[key].as_str().unwrap();
        let step = || named(name("step"), STEPS);
        let code = || input["status"].as_u64().unwrap() as u16;
        let days = input["days"].as_i64().map(|n| n as i32);
        let kind = row["tur"].as_str().unwrap();
        let actual = match kind {
            "response" => diagnosis(classify_response(
                target,
                code(),
                name("body"),
                input["wait"].as_u64().map(Duration::from_secs),
                step(),
            )),
            "health" => json!(health_status(code())),
            "error" => diagnosis(classify_error(
                target,
                named(name("kind"), ERRORS),
                step(),
                "test-detail",
            )),
            "retry" => json!(retryable(named(name("failure"), FAILURES), step())),
            "size" => json!(
                check_size(target, input["bytes"].as_i64().unwrap(), Some(&table)).map(diagnosis)
            ),
            "delete-unsupported" => {
                diagnosis(delete_unsupported(table.find(name("targetId")).unwrap()))
            }
            "mime" => json!(media_type(Path::new(name("file")))),
            "days" => json!(retention_days(storage, days)),
            "unrestricted-days" => json!(retention_days(&unrestricted, days)),
            "first" => json!(first_url(name("body"))),
            "id" => json!(id_from_url(name("url"))),
            "confirm" => {
                let body: Value = serde_json::from_str(name("body")).unwrap();
                let link = confirm(&body).unwrap();
                json!({"url":link.url,"fileId":link.id,"ownerToken":link.owner_token,"expiry":link.expires_at.map(Timestamp::as_second)})
            }
            "fixed-expiry" => {
                json!(fixed_expiry(target, now).unwrap().as_second() - now.as_second())
            }
            _ => panic!("{kind}"),
        };
        assert!(
            equivalent(&actual, &row["sonuc"]),
            "satır {} {kind}: {actual} != {}",
            index + 1,
            row["sonuc"]
        );
        count += 1;
    }
    assert_eq!(count, 174);
}

#[test]
fn retry_after_delta_ve_http_tarihi() {
    let now = "2027-01-01T00:00:00Z".parse().unwrap();
    assert_eq!(retry_after(" 12 ", now), Some(Duration::from_secs(12)));
    assert_eq!(
        retry_after("Fri, 01 Jan 2027 00:00:45 GMT", now),
        Some(Duration::from_secs(45))
    );
    assert_eq!(
        retry_after("Thu, 31 Dec 2026 23:59:59 GMT", now),
        Some(Duration::ZERO)
    );
    assert_eq!(retry_after("later", now), None);
}
