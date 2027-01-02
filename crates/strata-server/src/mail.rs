//! Sending notifications by e-mail.
//!
//! An e-mail leaves our control: it says which document it is about and
//! where to find it, and nothing else. Whether the recipient may view the
//! document is checked right before sending.
//!
//! The `notifications` table is the queue. A mail server that does not work
//! holds up nothing but the e-mails themselves, which are tried again later.

use std::sync::Arc;
use std::time::Duration;

use jiff::SignedDuration;
use jiff_sqlx::ToSqlx;
use lettre::message::Mailbox;
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::{Address, AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use strata_common::{DocumentAction, DocumentId, NotificationKind};
use uuid::Uuid;

use crate::error::ApiError;
use crate::{AppState, documents, identity};

const TIMEOUT: Duration = Duration::from_secs(30);

/// How often to look for e-mails that are due again.
const INTERVAL: Duration = Duration::from_secs(30);

/// Attempts at one e-mail, over about two days.
const MAX_ATTEMPTS: i32 = 12;

/// After this long, an attempt nobody finished counts as failed.
const LEASE: SignedDuration = SignedDuration::from_mins(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailEncryption {
    /// Starts in plain text and insists on switching to TLS.
    StartTls,
    /// TLS from the first byte.
    Tls,
    /// Only for a mail server on the same machine.
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailLanguage {
    English,
    German,
}

/// How to reach the mail server.
pub struct MailConfig {
    pub host: String,
    pub port: u16,
    pub encryption: MailEncryption,
    pub user: Option<String>,
    pub password: Option<String>,
    /// `Strata <dms@example.org>`
    pub from: String,
    pub language: MailLanguage,
}

pub(crate) struct Mailer {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
    language: MailLanguage,
}

impl Mailer {
    pub fn new(config: MailConfig) -> Result<Self, String> {
        let from = config
            .from
            .parse()
            .map_err(|error| format!("'{}' is not a sender: {error}", config.from))?;
        let tls = match config.encryption {
            MailEncryption::None => Tls::None,
            encryption => {
                let parameters =
                    TlsParameters::new(config.host.clone()).map_err(|error| error.to_string())?;
                match encryption {
                    MailEncryption::Tls => Tls::Wrapper(parameters),
                    _ => Tls::Required(parameters),
                }
            }
        };
        let mut transport = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&config.host)
            .port(config.port)
            .tls(tls)
            .timeout(Some(TIMEOUT));
        if let (Some(user), Some(password)) = (config.user, config.password) {
            transport = transport.credentials(Credentials::new(user, password));
        }
        Ok(Self {
            transport: transport.build(),
            from,
            language: config.language,
        })
    }
}

/// Whether mail can be sent to `address`.
pub(crate) fn check_address(address: &str) -> Result<(), ApiError> {
    if address.len() > 254 || address.parse::<Address>().is_err() {
        return Err(ApiError::Invalid(format!(
            "'{address}' is not an e-mail address"
        )));
    }
    Ok(())
}

/// Send e-mails for as long as the server runs.
pub async fn send_mails(state: Arc<AppState>) {
    loop {
        match send_next_mail(&state).await {
            Ok(true) => continue,
            Ok(false) => {}
            Err(error) => tracing::warn!(%error, "sending e-mails interrupted"),
        }
        tokio::select! {
            () = state.new_notifications.notified() => {}
            () = tokio::time::sleep(INTERVAL) => {}
        }
    }
}

#[derive(sqlx::FromRow)]
struct Due {
    id: i64,
    person: String,
    kind: String,
    document: Option<Uuid>,
    task: Option<Uuid>,
    mail_attempts: i32,
    unwanted: bool,
    email: Option<String>,
}

/// Send the next e-mail that is due. Returns whether to go on at once: not
/// if there is none, or the mail server does not work.
pub async fn send_next_mail(state: &AppState) -> Result<bool, ApiError> {
    let Some(mailer) = &state.mailer else {
        return Ok(false);
    };
    let now = strata_db::now();
    // No lock while talking to the mail server; if we never come back, the
    // e-mail is due again after the lease.
    let due: Option<Due> = sqlx::query_as(
        "UPDATE notifications n SET mail_attempts = mail_attempts + 1, mail_at = $2
         FROM users u
         WHERE u.name = n.person AND n.id = (
             SELECT id FROM notifications WHERE mail_at <= $1
             ORDER BY mail_at, id LIMIT 1 FOR UPDATE SKIP LOCKED)
         RETURNING n.id, n.person, n.kind, n.document, n.task, n.mail_attempts, u.email,
                   u.disabled OR n.read_at IS NOT NULL AS unwanted",
    )
    .bind(now.to_sqlx())
    .bind((now + LEASE).to_sqlx())
    .fetch_optional(&state.pool)
    .await?;
    let Some(due) = due else {
        return Ok(false);
    };
    let message = match due.unwanted {
        true => None,
        false => compose(state, mailer, &due).await?,
    };
    let Some(message) = message else {
        finish(state, due.id, None).await?;
        return Ok(true);
    };
    let Err(error) = mailer.transport.send(message).await else {
        finish(state, due.id, None).await?;
        return Ok(true);
    };
    if due.mail_attempts >= MAX_ATTEMPTS {
        tracing::error!(notification = due.id, %error, "giving up on an e-mail");
        finish(state, due.id, None).await?;
        sqlx::query("UPDATE notifications SET mail_failed = TRUE WHERE id = $1")
            .bind(due.id)
            .execute(&state.pool)
            .await?;
    } else {
        tracing::warn!(notification = due.id, %error, "an e-mail could not be sent");
        let minutes = 2_i64.pow(due.mail_attempts.unsigned_abs()).min(8 * 60);
        let again = strata_db::now() + SignedDuration::from_mins(minutes);
        finish(state, due.id, Some(again)).await?;
    }
    // Refused for good means this one; anything else would happen to the
    // next one too.
    Ok(error.is_permanent())
}

async fn finish(state: &AppState, id: i64, again: Option<jiff::Timestamp>) -> Result<(), ApiError> {
    sqlx::query("UPDATE notifications SET mail_at = $2 WHERE id = $1")
        .bind(id)
        .bind(again.map(|at| at.to_sqlx()))
        .execute(&state.pool)
        .await?;
    Ok(())
}

/// The e-mail, or `None` if there must not be one.
async fn compose(
    state: &AppState,
    mailer: &Mailer,
    due: &Due,
) -> Result<Option<Message>, ApiError> {
    let Some(address) = due.email.as_ref().and_then(|text| text.parse().ok()) else {
        return Ok(None);
    };
    let (mut title, mut link) = (None, format!("{}/notifications", state.public_url));
    if let Some(document) = due.document {
        let mut conn = state.pool.acquire().await?;
        let actor = identity::of_user(&mut conn, &due.person)
            .await?
            .into_actor();
        let view = DocumentAction::View;
        match documents::load_authorized(&mut conn, DocumentId(document), view, &actor).await {
            Ok(record) => title = Some(record.title),
            Err(ApiError::DocumentNotFound(_) | ApiError::Forbidden { .. }) => return Ok(None),
            Err(error) => return Err(error),
        }
        link = format!("{}/documents/{document}", state.public_url);
    }
    if let Some(task) = due.task {
        link = format!("{}/tasks/{task}", state.public_url);
    }
    let kind =
        serde_json::from_value(due.kind.as_str().into()).unwrap_or(NotificationKind::Message);
    let what = heading(kind, mailer.language);
    let subject = match &title {
        // Line breaks would start a new header.
        Some(title) => format!("{what}: {}", title.replace(char::is_control, " ")),
        None => what.to_owned(),
    };
    let body = match &title {
        Some(title) => format!("{what}:\n{title}\n\n{link}\n"),
        None => format!("{what}.\n\n{link}\n"),
    };
    let host = mailer.from.email.domain();
    let message = Message::builder()
        .from(mailer.from.clone())
        .to(Mailbox::new(None, address))
        // The same for every attempt, so that duplicates can be recognized.
        .message_id(Some(format!("<strata-{}@{host}>", due.id)))
        .subject(subject)
        .header(lettre::message::header::ContentType::TEXT_PLAIN)
        .body(body);
    match message {
        Ok(message) => Ok(Some(message)),
        Err(error) => {
            tracing::error!(notification = due.id, %error, "cannot write an e-mail");
            Ok(None)
        }
    }
}

fn heading(kind: NotificationKind, language: MailLanguage) -> &'static str {
    use MailLanguage::{English, German};
    use NotificationKind::{Message, Retention, Task, TaskEscalated, TaskOverdue};
    match (language, kind) {
        (English, Message) => "News in Strata",
        (English, Task) => "Your decision is needed",
        (English, TaskOverdue) => "Your decision is overdue",
        (English, TaskEscalated) => "A decision is overdue, please step in",
        (English, Retention) => "A retention period has ended",
        (German, Message) => "Neuigkeit in Strata",
        (German, Task) => "Deine Entscheidung ist gefragt",
        (German, TaskOverdue) => "Deine Entscheidung ist überfällig",
        (German, TaskEscalated) => "Eine Entscheidung ist überfällig, bitte spring ein",
        (German, Retention) => "Eine Aufbewahrungsfrist ist abgelaufen",
    }
}
