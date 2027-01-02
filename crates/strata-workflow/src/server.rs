//! The engine's connection to the core server, the only way to documents.
//!
//! Requests are made either with a caller's own credentials, or with the
//! engine's token on behalf of the person responsible for a flow. In the
//! latter case the server applies that person's current rights.

use std::collections::BTreeMap;
use std::time::Duration;

use axum::http::header::AUTHORIZATION;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use reqwest::{Method, RequestBuilder};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use strata_common::{
    Call, CallAnswer, DocumentEvents, DocumentId, DocumentStatus, Identity, NewNotification,
    ON_BEHALF_OF, PERSON_UNAVAILABLE, RUN, Trustee,
};
use uuid::Uuid;

use crate::error::ApiError;

/// Well below the time a step may take, see `engine::LEASE`.
const TIMEOUT: Duration = Duration::from_secs(10);

/// The server waits 20 seconds for other systems.
const CALL_TIMEOUT: Duration = Duration::from_secs(30);

pub(crate) struct Server {
    http: reqwest::Client,
    url: String,
    /// The engine's own token.
    token: Option<String>,
}

/// Why the server did not do something for a flow.
#[derive(Debug)]
pub(crate) enum Failure {
    /// May work later: the server is down or busy.
    Temporary(String),
    /// The document or folder is not there, or the person may not see it.
    NotFound(String),
    /// Will not work by trying again.
    Refused(String),
}

/// On whose behalf, and as part of which run.
#[derive(Clone, Copy)]
pub(crate) struct Mandate<'a> {
    pub person: &'a str,
    pub run: Option<Uuid>,
}

/// What flows look at in a document.
#[derive(Debug, Deserialize)]
pub(crate) struct Document {
    title: String,
    owner: String,
    doc_type: Option<String>,
    team: Option<String>,
    pub folder: Option<String>,
    pub status: DocumentStatus,
    pub metadata: BTreeMap<String, String>,
}

impl Document {
    /// A value by its name in conditions. Empty counts as not there.
    pub fn field(&self, name: &str) -> Option<String> {
        let value = match name {
            "title" => Some(self.title.clone()),
            "owner" => Some(self.owner.clone()),
            "doc_type" => self.doc_type.clone(),
            "team" => self.team.clone(),
            "folder" => self.folder.clone(),
            "status" => Some(self.status.to_string()),
            _ => self.metadata.get(name.strip_prefix("meta.")?).cloned(),
        };
        value.filter(|value| !value.trim().is_empty())
    }
}

#[derive(Deserialize)]
struct Found {
    total: usize,
    hits: Vec<Hit>,
}

#[derive(Deserialize)]
struct Hit {
    id: DocumentId,
}

#[derive(Deserialize)]
struct Directory {
    users: Vec<Person>,
    groups: Vec<String>,
}

#[derive(Deserialize)]
struct Connection {
    name: String,
}

#[derive(Deserialize)]
struct Person {
    name: String,
}

impl Server {
    pub fn new(url: &str, token: Option<&str>) -> Result<Self, reqwest::Error> {
        Ok(Self {
            http: reqwest::Client::builder().timeout(TIMEOUT).build()?,
            url: url.trim_end_matches('/').to_owned(),
            token: token.map(str::to_owned),
        })
    }

    /// Whom `credentials` belong to, or `None` if they are not valid.
    pub async fn identify(
        &self,
        credentials: HeaderMap,
    ) -> Result<Option<Identity>, reqwest::Error> {
        let response = self
            .http
            .get(format!("{}/auth/me", self.url))
            .headers(credentials)
            .send()
            .await?;
        if response.status() == StatusCode::UNAUTHORIZED {
            return Ok(None);
        }
        response.error_for_status()?.json().await.map(Some)
    }

    /// Who the engine is to the server, or `None` if its token is no good.
    pub async fn own_identity(&self) -> Result<Option<Identity>, reqwest::Error> {
        let token = self.token.as_deref().unwrap_or_default();
        // Not a valid header value means not a valid token either.
        let Ok(value) = HeaderValue::from_str(&format!("Bearer {token}")) else {
            return Ok(None);
        };
        self.identify(HeaderMap::from_iter([(AUTHORIZATION, value)]))
            .await
    }

    /// Whether the caller may view a document.
    pub async fn may_view(
        &self,
        credentials: &HeaderMap,
        document: DocumentId,
    ) -> Result<bool, ApiError> {
        let response = self
            .http
            .get(format!("{}/documents/{document}", self.url))
            .headers(credentials.clone())
            .send()
            .await
            .and_then(|response| match response.status() {
                StatusCode::NOT_FOUND => Ok(None),
                _ => response.error_for_status().map(Some),
            })
            .map_err(unavailable)?;
        Ok(response.is_some())
    }

    /// Refuse users and groups that do not exist.
    pub async fn check_trustees(
        &self,
        credentials: &HeaderMap,
        trustees: impl Iterator<Item = &Trustee>,
    ) -> Result<(), ApiError> {
        let directory: Directory = async {
            self.http
                .get(format!("{}/directory", self.url))
                .headers(credentials.clone())
                .send()
                .await?
                .error_for_status()?
                .json()
                .await
        }
        .await
        .map_err(unavailable)?;
        for trustee in trustees {
            let (kind, name, exists) = match trustee {
                Trustee::Anyone => continue,
                Trustee::Owner | Trustee::Manager => {
                    return Err(ApiError::Invalid("name users, groups, or anyone".into()));
                }
                Trustee::User(name) => (
                    "user",
                    name,
                    directory.users.iter().any(|user| user.name == *name),
                ),
                Trustee::Group(name) => ("group", name, directory.groups.contains(name)),
            };
            if !exists {
                return Err(ApiError::Invalid(format!("there is no {kind} '{name}'")));
            }
        }
        Ok(())
    }

    /// Refuse connections that do not exist or are not for the caller's flows.
    pub async fn check_connections(
        &self,
        credentials: &HeaderMap,
        names: &[String],
    ) -> Result<(), ApiError> {
        if names.is_empty() {
            return Ok(());
        }
        let known: Vec<Connection> = async {
            self.http
                .get(format!("{}/connections", self.url))
                .headers(credentials.clone())
                .send()
                .await?
                .error_for_status()?
                .json()
                .await
        }
        .await
        .map_err(unavailable)?;
        match names
            .iter()
            .find(|name| !known.iter().any(|connection| connection.name == **name))
        {
            Some(name) => Err(ApiError::Invalid(format!(
                "there is no connection '{name}', or you may not use it"
            ))),
            None => Ok(()),
        }
    }

    /// Returns how many people were told who did not know yet.
    pub async fn notify(
        &self,
        mandate: Option<Mandate<'_>>,
        news: &NewNotification,
    ) -> Result<u64, Failure> {
        #[derive(Deserialize)]
        struct Sent {
            notified: u64,
        }
        let url = format!("{}/notifications", self.url);
        let sent: Sent = self.send(self.http.post(url).json(news), mandate).await?;
        Ok(sent.notified)
    }

    /// Have the server call another system.
    pub async fn call(&self, mandate: Mandate<'_>, call: &Call) -> Result<CallAnswer, Failure> {
        let request = self
            .http
            .post(format!("{}/calls", self.url))
            .timeout(CALL_TIMEOUT)
            .json(call);
        self.send(request, Some(mandate)).await
    }

    /// Entries of the event feed after `seq`.
    pub async fn events(&self, after: u64, limit: usize) -> Result<DocumentEvents, Failure> {
        let request = self
            .http
            .get(format!("{}/events", self.url))
            .query(&[("after", after.to_string()), ("limit", limit.to_string())]);
        self.send(request, None).await
    }

    pub async fn document(
        &self,
        mandate: Mandate<'_>,
        document: DocumentId,
    ) -> Result<Document, Failure> {
        let request = self.http.get(format!("{}/documents/{document}", self.url));
        match self.send(request, Some(mandate)).await {
            Err(Failure::NotFound(_)) => Err(Failure::NotFound(format!(
                "the document is gone, or {} may not see it",
                mandate.person
            ))),
            answer => answer,
        }
    }

    /// The documents in `folder` and below that match `filter`, and how many
    /// there are in all.
    pub async fn search(
        &self,
        mandate: Mandate<'_>,
        folder: Option<&str>,
        filter: Option<&str>,
        most: usize,
    ) -> Result<(Vec<DocumentId>, usize), Failure> {
        let mut found = Vec::new();
        loop {
            let mut query = vec![
                ("limit", "200".to_owned()),
                ("offset", found.len().to_string()),
            ];
            query.extend(folder.map(|folder| ("folder", folder.to_owned())));
            query.extend(filter.map(|filter| ("filter", filter.to_owned())));
            let request = self.http.get(format!("{}/search", self.url)).query(&query);
            let page: Found = self.send(request, Some(mandate)).await?;
            let last = page.hits.is_empty();
            found.extend(page.hits.into_iter().map(|hit| hit.id));
            if last || found.len() >= page.total.min(most) {
                found.truncate(most);
                return Ok((found, page.total));
            }
        }
    }

    pub async fn update(
        &self,
        mandate: Mandate<'_>,
        document: DocumentId,
        changes: Value,
    ) -> Result<(), Failure> {
        let url = format!("{}/documents/{document}", self.url);
        let request = self.http.request(Method::PATCH, url).json(&changes);
        self.send::<Value>(request, Some(mandate)).await.map(drop)
    }

    pub async fn change_status(
        &self,
        mandate: Mandate<'_>,
        document: DocumentId,
        to: DocumentStatus,
        comment: Option<&str>,
    ) -> Result<(), Failure> {
        let request = self
            .http
            .post(format!("{}/documents/{document}/status", self.url))
            .json(&json!({ "to": to, "comment": comment }));
        self.send::<Value>(request, Some(mandate)).await.map(drop)
    }

    /// Make a request with the engine's token.
    async fn send<T: DeserializeOwned>(
        &self,
        request: RequestBuilder,
        mandate: Option<Mandate<'_>>,
    ) -> Result<T, Failure> {
        let Some(token) = &self.token else {
            return Err(Failure::Temporary(
                "the engine has no token for the server; set STRATA_WORKFLOW_TOKEN".into(),
            ));
        };
        let mut request = request.bearer_auth(token);
        if let Some(Mandate { person, run }) = mandate {
            request = request.header(ON_BEHALF_OF, person);
            if let Some(run) = run {
                request = request.header(RUN, run.to_string());
            }
        }
        let unreachable = |error: reqwest::Error| {
            tracing::warn!(%error, "request to the core server failed");
            Failure::Temporary("the server cannot be reached".into())
        };
        let response = request.send().await.map_err(unreachable)?;
        let status = response.status();
        if status.is_success() {
            return response.json().await.map_err(unreachable);
        }
        let answer: Value = response.json().await.unwrap_or_default();
        Err(failure(status, &answer))
    }
}

fn unavailable(error: reqwest::Error) -> ApiError {
    tracing::error!(%error, "the core server did not answer as expected");
    ApiError::ServerUnavailable
}

fn failure(status: StatusCode, answer: &Value) -> Failure {
    let reason = explain(status, answer);
    match status {
        StatusCode::UNAUTHORIZED => Failure::Temporary(
            "the server does not accept the engine's token; \
             both need the same STRATA_WORKFLOW_TOKEN"
                .into(),
        ),
        StatusCode::NOT_FOUND => Failure::NotFound(reason),
        StatusCode::REQUEST_TIMEOUT | StatusCode::TOO_MANY_REQUESTS => Failure::Temporary(reason),
        _ if status.is_server_error() => Failure::Temporary(reason),
        _ => Failure::Refused(reason),
    }
}

/// The server's answer in words, with everything it says about single
/// fields, so that the log of a run tells what to correct.
fn explain(status: StatusCode, answer: &Value) -> String {
    let Some(error) = answer["error"].as_str() else {
        return format!("the server answered {status}");
    };
    if answer["reason"] == PERSON_UNAVAILABLE {
        return format!("{error}; somebody else has to become responsible for the flow");
    }
    let mut text = error.to_owned();
    if let Some(fields) = answer["fields"].as_object() {
        let fields: Vec<_> = fields
            .iter()
            .map(|(key, problem)| format!("{key} is {}", problem.as_str().unwrap_or("wrong")))
            .collect();
        text = format!("{text}: {}", fields.join(", "));
    }
    if let Some(types) = answer["doc_types"].as_array() {
        let types: Vec<_> = types.iter().filter_map(Value::as_str).collect();
        text = format!("{text}: {}", types.join(", "));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusals_say_what_to_correct() {
        let answer = json!({ "error": "details are wrong",
                             "fields": { "amount": "missing", "due": "invalid" } });
        assert_eq!(
            explain(StatusCode::UNPROCESSABLE_ENTITY, &answer),
            "details are wrong: amount is missing, due is invalid"
        );
        let answer = json!({ "error": "only certain types", "doc_types": ["Invoice", "Receipt"] });
        assert_eq!(
            explain(StatusCode::UNPROCESSABLE_ENTITY, &answer),
            "only certain types: Invoice, Receipt"
        );
    }

    #[test]
    fn only_what_may_pass_is_tried_again() {
        let temporary = |status| matches!(failure(status, &Value::Null), Failure::Temporary(_));
        for status in [
            StatusCode::BAD_GATEWAY,
            StatusCode::INTERNAL_SERVER_ERROR,
            StatusCode::TOO_MANY_REQUESTS,
            StatusCode::UNAUTHORIZED,
        ] {
            assert!(temporary(status), "{status}");
        }
        for status in [
            StatusCode::FORBIDDEN,
            StatusCode::NOT_FOUND,
            StatusCode::CONFLICT,
            StatusCode::UNPROCESSABLE_ENTITY,
        ] {
            assert!(!temporary(status), "{status}");
        }
    }
}
