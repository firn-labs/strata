//! What the nodes of a flow can be told to do.
//!
//! Definitions keep a node's settings as plain JSON; [`NodeConfig::of`] reads
//! them. It runs when a flow is saved, so that mistakes show up in the editor
//! and not in the middle of a run.

use std::collections::BTreeMap;

use jiff::Timestamp;
use jiff::civil::{Date, Time, Weekday};
use jiff::tz::TimeZone;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use strata_common::{
    CallMethod, DocumentEvent, DocumentEventKind, DocumentStatus, FilterExpr, Trustee,
};

use crate::condition::Condition;
use crate::flow::{FlowNode, NodeKind};
use crate::template;

#[derive(Debug)]
pub enum NodeConfig {
    Trigger(Trigger),
    Step(Action),
    Condition(Condition),
    Approval(Approval),
}

impl NodeConfig {
    pub fn of(node: &FlowNode) -> Result<Self, String> {
        let config = match &node.config {
            Value::Null => json!({}),
            config => config.clone(),
        };
        match node.kind {
            NodeKind::Trigger => Trigger::read(config).map(Self::Trigger),
            NodeKind::Step => Action::read(config).map(Self::Step),
            NodeKind::Condition => Condition::read(config).map(Self::Condition),
            NodeKind::Approval => Approval::read(config).map(Self::Approval),
        }
    }
}

pub(crate) fn parse<T: DeserializeOwned>(config: Value) -> Result<T, String> {
    serde_json::from_value(config).map_err(|error| error.to_string())
}

/// What starts a flow: `{"source": "manual"}` unless given.
#[derive(Debug, Deserialize)]
#[serde(
    tag = "source",
    rename_all = "snake_case",
    rename_all_fields = "snake_case",
    deny_unknown_fields
)]
pub enum Trigger {
    /// Somebody starts it.
    Manual {},
    /// A document was put into a folder.
    Filed {
        folder: Option<String>,
        /// Also in the folders below. Default: yes.
        subfolders: Option<bool>,
        doc_type: Option<String>,
    },
    /// A document's status changed.
    StatusChanged {
        from: Option<DocumentStatus>,
        to: Option<DocumentStatus>,
        folder: Option<String>,
        subfolders: Option<bool>,
        doc_type: Option<String>,
    },
    /// At certain times.
    Schedule {
        /// `07:30`
        at: String,
        /// Such as `Europe/Berlin`.
        time_zone: String,
        /// Only on these days of the week…
        #[serde(default)]
        weekdays: Vec<Day>,
        /// …or of the month. Where a month is shorter, its last day counts.
        #[serde(default)]
        month_days: Vec<i8>,
        /// Start a run for every document in this folder and below…
        folder: Option<String>,
        /// …that matches this filter, as in the search.
        filter: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Day {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Day {
    fn weekday(self) -> Weekday {
        match self {
            Day::Monday => Weekday::Monday,
            Day::Tuesday => Weekday::Tuesday,
            Day::Wednesday => Weekday::Wednesday,
            Day::Thursday => Weekday::Thursday,
            Day::Friday => Weekday::Friday,
            Day::Saturday => Weekday::Saturday,
            Day::Sunday => Weekday::Sunday,
        }
    }
}

impl Trigger {
    fn read(mut config: Value) -> Result<Self, String> {
        if let Some(settings) = config.as_object_mut() {
            settings.entry("source").or_insert(json!("manual"));
        }
        let trigger: Self = parse(config)?;
        match &trigger {
            Trigger::Manual {} => {}
            Trigger::Filed { folder, .. } | Trigger::StatusChanged { folder, .. } => {
                check_folder(folder.as_deref())?;
            }
            Trigger::Schedule {
                at,
                time_zone,
                weekdays,
                month_days,
                folder,
                filter,
            } => {
                time_of_day(at)?;
                zone(time_zone)?;
                if !weekdays.is_empty() && !month_days.is_empty() {
                    return Err("choose days of the week or of the month, not both".into());
                }
                if month_days.iter().any(|day| !(1..=31).contains(day)) {
                    return Err("days of the month go from 1 to 31".into());
                }
                check_folder(folder.as_deref())?;
                if let Some(filter) = filter {
                    FilterExpr::parse(filter).map_err(|error| format!("filter: {error}"))?;
                }
            }
        }
        Ok(trigger)
    }

    /// Whether `event` is what this trigger waits for.
    pub fn matches(&self, event: &DocumentEvent) -> bool {
        let (folder, subfolders, doc_type) = match (self, event.kind) {
            (
                Trigger::Filed {
                    folder,
                    subfolders,
                    doc_type,
                },
                DocumentEventKind::Filed,
            ) => (folder, subfolders, doc_type),
            (
                Trigger::StatusChanged {
                    from,
                    to,
                    folder,
                    subfolders,
                    doc_type,
                },
                DocumentEventKind::StatusChanged {
                    from: was,
                    to: became,
                },
            ) if from.is_none_or(|status| status == was)
                && to.is_none_or(|status| status == became) =>
            {
                (folder, subfolders, doc_type)
            }
            _ => return false,
        };
        let here = folder.as_deref().is_none_or(|wanted| {
            event.folder.as_deref().is_some_and(|folder| {
                folder == wanted
                    || (subfolders.unwrap_or(true)
                        && folder
                            .strip_prefix(wanted)
                            .is_some_and(|rest| rest.starts_with('/')))
            })
        });
        here && (doc_type.is_none() || *doc_type == event.doc_type)
    }

    /// When a schedule fires next after `now`. `None` for other triggers.
    pub fn next_after(&self, now: Timestamp) -> Option<Timestamp> {
        let Trigger::Schedule {
            at,
            time_zone,
            weekdays,
            month_days,
            ..
        } = self
        else {
            return None;
        };
        let (time, zone) = (time_of_day(at).ok()?, zone(time_zone).ok()?);
        let due = |date: Date| {
            let day_of_month = |day: &i8| date.day() == (*day).min(date.days_in_month());
            match (&weekdays[..], &month_days[..]) {
                ([], []) => true,
                (days, []) => days.iter().any(|day| day.weekday() == date.weekday()),
                (_, days) => days.iter().any(day_of_month),
            }
        };
        let today = now.to_zoned_datetime(zone.clone()).date();
        // Every selection of days occurs at least once within a month.
        today
            .series(jiff::ToSpan::day(1))
            .take(40)
            .filter(|date| due(*date))
            // An hour skipped in spring counts as the one after it; one that
            // occurs twice in autumn counts once.
            .filter_map(|date| date.to_datetime(time).to_zoned_datetime(zone.clone()).ok())
            .map(|moment| moment.timestamp())
            .find(|moment| *moment > now)
    }
}

fn time_of_day(text: &str) -> Result<Time, String> {
    (text.len() == 5)
        .then(|| Time::strptime("%H:%M", text).ok())
        .flatten()
        .ok_or_else(|| format!("{text:?} is not a time of day such as \"07:30\""))
}

fn zone(name: &str) -> Result<TimeZone, String> {
    TimeZone::get(name)
        .map_err(|_| format!("{name:?} is not a time zone such as \"Europe/Berlin\""))
}

/// Folders are written the way the server writes them, because events are
/// compared with them.
fn check_folder(folder: Option<&str>) -> Result<(), String> {
    let well_formed = |path: &str| {
        path.strip_prefix('/').is_some_and(|path| {
            path.split('/')
                .all(|name| !name.is_empty() && name.trim() == name)
        })
    };
    match folder {
        Some(path) if !well_formed(path) => {
            Err(format!("{path:?} is not a folder such as \"/a/b\""))
        }
        _ => Ok(()),
    }
}

/// What a step does.
#[derive(Debug, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "snake_case",
    rename_all_fields = "snake_case",
    deny_unknown_fields
)]
pub enum Action {
    /// Set single details; `null` removes one. The values may have gaps.
    SetMetadata {
        values: BTreeMap<String, Option<String>>,
    },
    Move {
        folder: String,
    },
    ChangeStatus {
        to: DocumentStatus,
        comment: Option<String>,
    },
    /// Tell users and groups something.
    Notify {
        to: Vec<Trustee>,
        text: String,
    },
    /// Call another system.
    Call {
        /// The name of a connection, which has the address and the secrets.
        connection: String,
        method: CallMethod,
        /// Continues the connection's address; may have gaps.
        #[serde(default)]
        path: String,
        /// JSON; texts in it may have gaps.
        body: Option<Value>,
        /// Values of the answer to keep for later steps: the name they get
        /// in the run's input, and where they are, such as `items.0.price`.
        #[serde(default)]
        save: BTreeMap<String, String>,
    },
}

/// Longer texts are refused by the server.
const MAX_MESSAGE: usize = 4000;

impl Action {
    fn read(config: Value) -> Result<Self, String> {
        let action: Self = parse(config)?;
        match &action {
            Action::SetMetadata { values } => {
                if values.is_empty() || values.keys().any(|key| key.trim().is_empty()) {
                    return Err("set_metadata needs the details to set".into());
                }
                for value in values.values().flatten() {
                    template::check(value)?;
                }
            }
            Action::Move { folder } => check_folder(Some(folder))?,
            Action::ChangeStatus { to, .. } => {
                if *to == DocumentStatus::Draft {
                    return Err("no document becomes a draft again".into());
                }
            }
            Action::Notify { to, text } => {
                if to.is_empty() || !to.iter().all(is_somebody) {
                    return Err("notify needs users or groups".into());
                }
                if text.trim().is_empty() || text.chars().count() > MAX_MESSAGE {
                    return Err(format!(
                        "notify needs a text of up to {MAX_MESSAGE} characters"
                    ));
                }
            }
            Action::Call {
                connection,
                method,
                path,
                body,
                save,
            } => {
                if connection.trim().is_empty() {
                    return Err("call needs a connection".into());
                }
                if !(path.is_empty() || path.starts_with(['/', '?'])) {
                    return Err(format!("the path {path:?} must start with \"/\""));
                }
                template::check(path)?;
                if let Some(body) = body {
                    if *method == CallMethod::Get {
                        return Err("get sends no body".into());
                    }
                    for text in template::texts(body) {
                        template::check(text)?;
                    }
                }
                for (name, place) in save {
                    let well_formed = !name.is_empty()
                        && name
                            .chars()
                            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'));
                    if !well_formed {
                        return Err(format!(
                            "{name:?} is not a name; use letters, digits, '_', and '-'"
                        ));
                    }
                    if place.split('.').any(|part| part.trim().is_empty()) {
                        return Err(format!("{place:?} is not a place in the answer"));
                    }
                }
            }
        }
        Ok(action)
    }

    /// Whether the document has to be looked at first.
    pub fn needs_document(&self) -> bool {
        match self {
            Action::SetMetadata { .. } | Action::Move { .. } | Action::ChangeStatus { .. } => true,
            Action::Notify { .. } => false,
            Action::Call { path, body, .. } => {
                template::needs_document(path)
                    || body
                        .iter()
                        .flat_map(template::texts)
                        .any(template::needs_document)
            }
        }
    }
}

fn is_somebody(who: &Trustee) -> bool {
    matches!(who, Trustee::User(_) | Trustee::Group(_))
}

/// Whom an approval asks, and what happens if nobody answers.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Approval {
    /// Any one of them decides.
    pub assignees: Vec<Trustee>,
    #[serde(default)]
    pub instructions: String,
    pub due_days: Option<u16>,
    /// May decide as well once the task is overdue.
    #[serde(default)]
    pub escalate_to: Vec<Trustee>,
}

impl Approval {
    fn read(config: Value) -> Result<Self, String> {
        let approval: Self = parse(config)?;
        if approval.assignees.is_empty() {
            return Err("an approval needs somebody to ask".into());
        }
        if approval.people().any(|who| !is_somebody(who)) {
            return Err("an approval asks users or groups".into());
        }
        if approval
            .due_days
            .is_some_and(|days| !(1..=365).contains(&days))
        {
            return Err("due_days goes from 1 to 365".into());
        }
        if approval.due_days.is_none() && !approval.escalate_to.is_empty() {
            return Err("escalate_to needs due_days".into());
        }
        Ok(approval)
    }

    pub fn people(&self) -> impl Iterator<Item = &Trustee> {
        self.assignees.iter().chain(&self.escalate_to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use strata_common::DocumentId;

    fn trigger(config: Value) -> Trigger {
        Trigger::read(config).unwrap()
    }

    fn event(kind: DocumentEventKind, folder: &str) -> DocumentEvent {
        DocumentEvent {
            seq: 1,
            document: DocumentId::new(),
            kind,
            folder: Some(folder.into()),
            doc_type: Some("Invoice".into()),
            by: "nora".into(),
            run: None,
            at: Timestamp::UNIX_EPOCH,
        }
    }

    #[test]
    fn triggers_match_by_place_type_and_status() {
        let filed = |folder| event(DocumentEventKind::Filed, folder);
        let invoices =
            trigger(json!({ "source": "filed", "folder": "/in", "doc_type": "Invoice" }));
        assert!(invoices.matches(&filed("/in")));
        assert!(invoices.matches(&filed("/in/2027")));
        assert!(!invoices.matches(&filed("/inbox")));
        let only_here = json!({ "source": "filed", "folder": "/in", "subfolders": false });
        assert!(!trigger(only_here).matches(&filed("/in/2027")));
        assert!(!trigger(json!({ "source": "filed", "doc_type": "Note" })).matches(&filed("/in")));
        assert!(trigger(json!({ "source": "filed" })).matches(&filed("/anywhere")));

        let used = event(
            DocumentEventKind::StatusChanged {
                from: DocumentStatus::Draft,
                to: DocumentStatus::InUse,
            },
            "/in",
        );
        assert!(!invoices.matches(&used));
        assert!(trigger(json!({ "source": "status_changed", "to": "in_use" })).matches(&used));
        assert!(!trigger(json!({ "source": "status_changed", "to": "archived" })).matches(&used));
        let from = json!({ "source": "status_changed", "from": "archived" });
        assert!(!trigger(from).matches(&used));
        assert!(!trigger(json!({})).matches(&used));
    }

    fn next(config: Value, after: &str) -> String {
        let mut schedule = json!({ "source": "schedule", "time_zone": "Europe/Berlin" });
        for (key, value) in config.as_object().unwrap() {
            schedule[key] = value.clone();
        }
        trigger(schedule)
            .next_after(after.parse().unwrap())
            .unwrap()
            .to_string()
    }

    #[test]
    fn schedules_follow_the_clock_on_the_wall() {
        let daily = || json!({ "at": "07:30" });
        // 2027-01-01 is a Friday; Berlin is an hour ahead in winter, two in summer.
        assert_eq!(
            next(daily(), "2027-01-01T06:29:59Z"),
            "2027-01-01T06:30:00Z"
        );
        assert_eq!(
            next(daily(), "2027-01-01T06:30:00Z"),
            "2027-01-02T06:30:00Z"
        );
        assert_eq!(
            next(daily(), "2027-07-01T00:00:00Z"),
            "2027-07-01T05:30:00Z"
        );
        let mondays = json!({ "at": "07:30", "weekdays": ["monday"] });
        assert_eq!(
            next(mondays, "2027-01-01T00:00:00Z"),
            "2027-01-04T06:30:00Z"
        );
    }

    #[test]
    fn the_last_day_of_the_month_exists_every_month() {
        let last = || json!({ "at": "12:00", "month_days": [31] });
        assert_eq!(next(last(), "2027-01-31T12:00:00Z"), "2027-02-28T11:00:00Z");
        assert_eq!(next(last(), "2028-02-01T00:00:00Z"), "2028-02-29T11:00:00Z");
    }

    #[test]
    fn changing_the_clocks_neither_skips_nor_repeats() {
        let night = || json!({ "at": "02:30" });
        // In spring there is no 02:30; it fires an hour later.
        assert_eq!(
            next(night(), "2027-03-27T12:00:00Z"),
            "2027-03-28T01:30:00Z"
        );
        // In autumn there are two; only the first one counts.
        assert_eq!(
            next(night(), "2027-10-30T12:00:00Z"),
            "2027-10-31T00:30:00Z"
        );
        assert_eq!(
            next(night(), "2027-10-31T00:30:00Z"),
            "2027-11-01T01:30:00Z"
        );
    }

    #[test]
    fn settings_that_make_no_sense_are_refused() {
        let node = |kind, config| FlowNode {
            id: "n".into(),
            kind,
            config,
        };
        let zone = "Europe/Berlin";
        for (kind, config, hint) in [
            (NodeKind::Trigger, json!({ "source": "capture" }), "capture"),
            (
                NodeKind::Trigger,
                json!({ "source": "filed", "foldr": "/a" }),
                "foldr",
            ),
            (
                NodeKind::Trigger,
                json!({ "source": "filed", "folder": "a/" }),
                "folder",
            ),
            (NodeKind::Trigger, json!({ "source": "schedule" }), "at"),
            (
                NodeKind::Trigger,
                json!({ "source": "schedule", "at": "7", "time_zone": zone }),
                "time of day",
            ),
            (
                NodeKind::Trigger,
                json!({ "source": "schedule", "at": "07:00", "time_zone": "Mars" }),
                "Mars",
            ),
            (
                NodeKind::Trigger,
                json!({ "source": "schedule", "at": "07:00", "time_zone": zone,
                        "filter": "type:" }),
                "filter",
            ),
            (NodeKind::Step, json!({}), "action"),
            (
                NodeKind::Step,
                json!({ "action": "set_metadata", "values": {} }),
                "details",
            ),
            (NodeKind::Step, json!({ "action": "move" }), "folder"),
            (
                NodeKind::Step,
                json!({ "action": "change_status", "to": "draft" }),
                "draft",
            ),
            (NodeKind::Approval, json!({ "assignees": [] }), "somebody"),
            (
                NodeKind::Approval,
                json!({ "assignees": ["anyone"] }),
                "users or groups",
            ),
            (
                NodeKind::Approval,
                json!({ "assignees": [{ "user": "nora" }], "escalate_to": [{ "user": "emil" }] }),
                "due_days",
            ),
        ] {
            let problem = NodeConfig::of(&node(kind, config.clone())).unwrap_err();
            assert!(problem.contains(hint), "{config}: {problem}");
        }
    }
}
