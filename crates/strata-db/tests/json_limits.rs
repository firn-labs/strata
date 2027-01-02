//! What the JSON library has to guarantee with the features the services use
//! it with. They come from `sqlx`, which is why the test is here.

use serde_json::{Value, json};

/// Untrusted JSON must not decide how much of the stack is used, see
/// RUSTSEC-2026-0650.
#[test]
fn nesting_has_a_limit() {
    let nested = |inner: &str| format!("{}{inner}{}", "[".repeat(100), "]".repeat(100));
    let wrapped =
        |inner: String| json!({ "$serde_json::private::RawValue": nested(&inner) }).to_string();
    let accepted = |text: &str| serde_json::from_str::<Value>(text).is_ok();

    assert!(accepted(&nested("1")));
    assert!(!accepted(&nested(&nested("1"))));
    assert!(!accepted(&wrapped(wrapped(wrapped("1".into())))));
}
