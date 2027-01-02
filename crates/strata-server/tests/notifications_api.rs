//! Notifications: who gets them, what they reveal, and the e-mails
//! (PRESERVE-07, WORKFLOW-04).

mod common;

use std::sync::{Arc, Mutex};

use axum::http::{Request, StatusCode};
use common::Server;
use serde_json::{Value, json};
use sqlx::PgPool;
use strata_server::{AppState, MailConfig, MailEncryption, MailLanguage, send_next_mail};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const TOKEN: &str = "a token only the two services know";

/// A mail server on this machine.
#[derive(Clone, Default)]
struct Post {
    /// Recipient and text of every e-mail.
    received: Arc<Mutex<Vec<(String, String)>>>,
    /// Answer to recipients instead of accepting them.
    refusal: Arc<Mutex<Option<&'static str>>>,
}

impl Post {
    async fn listen(&self) -> u16 {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let post = self.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(post.clone().talk(stream));
            }
        });
        port
    }

    async fn talk(self, stream: tokio::net::TcpStream) {
        let (input, mut output) = stream.into_split();
        let mut lines = BufReader::new(input).lines();
        output.write_all(b"220 hello\r\n").await.unwrap();
        let (mut recipient, mut text, mut reading) = (String::new(), String::new(), false);
        while let Ok(Some(line)) = lines.next_line().await {
            let answer = if reading {
                if line != "." {
                    text += &format!("{line}\n");
                    continue;
                }
                reading = false;
                let mail = (recipient.clone(), std::mem::take(&mut text));
                self.received.lock().unwrap().push(mail);
                "250 ok"
            } else if line.starts_with("RCPT") {
                recipient = line;
                self.refusal.lock().unwrap().unwrap_or("250 ok")
            } else if line == "DATA" {
                reading = true;
                "354 go on"
            } else {
                "250 ok"
            };
            let answer = format!("{answer}\r\n");
            if output.write_all(answer.as_bytes()).await.is_err() {
                return;
            }
        }
    }

    fn received(&self) -> Vec<(String, String)> {
        self.received.lock().unwrap().clone()
    }
}

async fn server(pool: &PgPool, mail_port: Option<u16>) -> Server {
    let mut state = AppState::new(pool.clone()).public_url("https://dms.example");
    if let Some(port) = mail_port {
        let config = MailConfig {
            host: "127.0.0.1".into(),
            port,
            encryption: MailEncryption::None,
            user: None,
            password: None,
            from: "Strata <dms@dms.example>".into(),
            language: MailLanguage::English,
        };
        state = state.mail(config).unwrap();
    }
    let server = common::serve(pool, state).await;
    server.state.set_workflow_token(Some(TOKEN)).await.unwrap();
    for user in ["alice", "bob"] {
        let body = json!({ "email": format!("{user}@dms.example") });
        let uri = format!("/users/{user}");
        let (status, shown) = server.send("admin", "PATCH", &uri, body).await;
        assert_eq!(status, StatusCode::OK, "{shown}");
        assert_eq!(shown["email"], format!("{user}@dms.example"));
    }
    server
}

fn message(to: Value, document: Option<&str>, key: &str) -> Value {
    json!({
        "to": to, "kind": "message", "subject": "Invoices", "text": "Confidential remark",
        "document": document, "task": null, "key": key,
    })
}

/// Send as the workflow engine, for itself or for somebody.
async fn notify(server: &Server, person: Option<&str>, body: Value) -> (StatusCode, Value) {
    let mut request =
        Request::post("/notifications").header("authorization", format!("Bearer {TOKEN}"));
    if let Some(person) = person {
        request = request.header("x-strata-on-behalf-of", person);
    }
    let (status, _, answer) = server.exchange(request, body).await;
    (status, answer)
}

async fn inbox(server: &Server, user: &str) -> Value {
    server
        .send(user, "GET", "/notifications", Value::Null)
        .await
        .1
}

/// A document only Alice may see.
async fn private(server: &Server) -> String {
    let body = json!({ "title": "Salaries" });
    let (status, doc) = server.send("alice", "POST", "/documents", body).await;
    assert_eq!(status, StatusCode::CREATED, "{doc}");
    doc["id"].as_str().unwrap().to_owned()
}

async fn mail_everything(server: &Server) {
    while send_next_mail(&server.state).await.unwrap() {}
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn everybody_gets_their_own_once(pool: PgPool) {
    let server = server(&pool, None).await;
    common::account(&pool, "bob", &["accounting"]).await;
    common::account(&pool, "carol", &["accounting"]).await;
    sqlx::query("UPDATE users SET disabled = TRUE WHERE name = 'carol'")
        .execute(&pool)
        .await
        .unwrap();
    let to = json!([{ "group": "accounting" }, { "user": "bob" }, { "user": "alice" }]);
    let (status, sent) = notify(&server, Some("alice"), message(to.clone(), None, "a")).await;
    assert_eq!(status, StatusCode::OK, "{sent}");
    assert_eq!(sent["notified"], 2);
    let (_, sent) = notify(&server, Some("alice"), message(to, None, "a")).await;
    assert_eq!(sent["notified"], 0);
    let bob = json!([{ "user": "bob" }]);
    notify(&server, None, message(bob.clone(), None, "b")).await;
    notify(&server, None, message(bob, None, "c")).await;

    let seen: Value = server
        .send("bob", "GET", "/notifications?limit=2", Value::Null)
        .await
        .1;
    assert_eq!(seen["unread"], 3);
    assert_eq!(seen["notifications"].as_array().unwrap().len(), 2);
    assert_eq!(seen["notifications"][0]["text"], "Confidential remark");
    assert_eq!(seen["notifications"][0]["read"], false);

    // One, then all up to the second; the newest stays unread.
    let second = seen["notifications"][1]["id"].as_i64().unwrap();
    // Alice cannot do that for Bob.
    let read = json!({ "up_to": second });
    server
        .send("alice", "POST", "/notifications/read", read.clone())
        .await;
    assert_eq!(inbox(&server, "bob").await["unread"], 3);
    server
        .send(
            "bob",
            "POST",
            "/notifications/read",
            json!({ "id": second }),
        )
        .await;
    assert_eq!(inbox(&server, "bob").await["unread"], 2);
    server
        .send("bob", "POST", "/notifications/read", read)
        .await;
    let uri = "/notifications?unread=true";
    let (_, unread) = server.send("bob", "GET", uri, Value::Null).await;
    assert_eq!(unread["unread"], 1);
    assert_eq!(unread["notifications"].as_array().unwrap().len(), 1);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn a_notification_does_not_open_a_document(pool: PgPool) {
    let server = server(&pool, None).await;
    let id = private(&server).await;
    let to = json!([{ "user": "alice" }, { "user": "bob" }]);
    // Bob's flow cannot even point at it.
    let (status, _) = notify(&server, Some("bob"), message(to.clone(), Some(&id), "x")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    notify(&server, Some("alice"), message(to, Some(&id), "x")).await;
    let alice = inbox(&server, "alice").await;
    assert_eq!(alice["notifications"][0]["document"]["title"], "Salaries");
    let bob = inbox(&server, "bob").await;
    assert_eq!(bob["notifications"][0]["document"], Value::Null);
    assert!(!bob.to_string().contains(&id) && !bob.to_string().contains("Salaries"));
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn not_everybody_may_notify_others(pool: PgPool) {
    let server = server(&pool, None).await;
    let bob = json!([{ "user": "bob" }]);
    let body = message(bob, None, "x");
    let (status, _) = server
        .send("alice", "POST", "/notifications", body.clone())
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server.send("admin", "POST", "/notifications", body).await;
    assert_eq!(status, StatusCode::OK);
    for wrong in [json!(["anyone"]), json!([{ "user": "nobody" }])] {
        let (status, _) = notify(&server, None, message(wrong, None, "y")).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn an_email_says_only_title_and_link(pool: PgPool) {
    let post = Post::default();
    let port = post.listen().await;
    let server = server(&pool, Some(port)).await;
    let id = private(&server).await;
    let to = json!([{ "user": "alice" }, { "user": "bob" }, { "user": "carol" }]);
    notify(&server, Some("alice"), message(to, Some(&id), "x")).await;
    mail_everything(&server).await;
    // Bob may not see the document, and Carol has no address.
    let received = post.received();
    assert_eq!(received.len(), 1, "{received:?}");
    let (recipient, text) = &received[0];
    assert!(recipient.contains("alice@dms.example"));
    assert!(text.contains("Subject: News in Strata: Salaries"), "{text}");
    assert!(
        text.contains(&format!("https://dms.example/documents/{id}")),
        "{text}"
    );
    assert!(
        !text.contains("Confidential") && !text.contains("Invoices"),
        "{text}"
    );
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn a_title_cannot_add_headers(pool: PgPool) {
    let post = Post::default();
    let port = post.listen().await;
    let server = server(&pool, Some(port)).await;
    let id = private(&server).await;
    sqlx::query("UPDATE documents SET title = E'Hi\\r\\nBcc: eve@evil.example'")
        .execute(&pool)
        .await
        .unwrap();
    let to = json!([{ "user": "alice" }]);
    notify(&server, None, message(to, Some(&id), "x")).await;
    mail_everything(&server).await;
    let (_, text) = &post.received()[0];
    let headers = text.split("\n\n").next().unwrap();
    assert!(!headers.contains("\nBcc"), "{headers}");
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn mail_trouble_passes_or_ends_but_disturbs_nobody(pool: PgPool) {
    let post = Post::default();
    let port = post.listen().await;
    let server = server(&pool, Some(port)).await;
    let waiting = async || -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM notifications WHERE mail_at IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let later = async || {
        sqlx::query("UPDATE notifications SET mail_at = now() WHERE mail_at IS NOT NULL")
            .execute(&pool)
            .await
            .unwrap();
    };
    let alice = json!([{ "user": "alice" }]);
    *post.refusal.lock().unwrap() = Some("451 come back later");
    let (status, _) = notify(&server, None, message(alice.clone(), None, "x")).await;
    assert_eq!(status, StatusCode::OK);
    // Not again at once.
    assert!(!send_next_mail(&server.state).await.unwrap());
    assert!(!send_next_mail(&server.state).await.unwrap());
    assert_eq!(waiting().await, 1);
    *post.refusal.lock().unwrap() = None;
    later().await;
    mail_everything(&server).await;
    assert_eq!(post.received().len(), 1);
    assert_eq!(waiting().await, 0);

    // What is never accepted is given up in the end.
    *post.refusal.lock().unwrap() = Some("550 no such person");
    notify(&server, None, message(alice.clone(), None, "y")).await;
    for _ in 0..12 {
        later().await;
        mail_everything(&server).await;
    }
    assert_eq!(waiting().await, 0);

    // Read before it was sent: no need for an e-mail any more.
    *post.refusal.lock().unwrap() = None;
    notify(&server, None, message(alice, None, "z")).await;
    let all = json!({ "up_to": i64::MAX });
    server
        .send("alice", "POST", "/notifications/read", all)
        .await;
    mail_everything(&server).await;
    assert_eq!(post.received().len(), 1);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn addresses_are_checked_and_can_be_removed(pool: PgPool) {
    let server = server(&pool, None).await;
    for wrong in ["nobody", "a@b@c", "a@b\r\nRCPT TO:<c@d>", "a b@c.de"] {
        let body = json!({ "email": wrong });
        let (status, _) = server.send("admin", "PATCH", "/users/alice", body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{wrong}");
    }
    let (_, user) = server
        .send("admin", "PATCH", "/users/alice", json!({ "email": "" }))
        .await;
    assert_eq!(user["email"], Value::Null);
}
