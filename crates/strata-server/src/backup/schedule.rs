//! A backup every day, and an end to old ones.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use jiff::civil::Time;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::PgConnection;

use super::{Backup, Backups};
use crate::AppState;

/// How often to look whether one is due.
const INTERVAL: Duration = Duration::from_secs(60);

/// When to try again after one failed.
const PAUSE: Duration = Duration::from_secs(60 * 60);

/// When backups are made, and how many of them are kept.
pub struct Schedule {
    at: Time,
    time_zone: TimeZone,
    keep: usize,
}

#[derive(Serialize)]
pub struct ScheduleView {
    pub at: String,
    pub time_zone: String,
    pub keep: usize,
}

impl Schedule {
    /// `at` such as `02:30`, in a time zone such as `Europe/Berlin`.
    pub fn new(at: &str, time_zone: &str, keep: usize) -> anyhow::Result<Self> {
        anyhow::ensure!(keep > 0, "at least one backup has to be kept");
        Ok(Self {
            at: Time::strptime("%H:%M", at).context("not a time such as 02:30")?,
            time_zone: TimeZone::get(time_zone).context("not a time zone such as Europe/Berlin")?,
            keep,
        })
    }

    pub fn view(&self) -> ScheduleView {
        ScheduleView {
            at: self.at.strftime("%H:%M").to_string(),
            time_zone: self.time_zone.iana_name().unwrap_or("UTC").to_owned(),
            keep: self.keep,
        }
    }

    /// The last time before `now` at which there should have been a backup.
    fn due(&self, now: Timestamp) -> Option<Timestamp> {
        let today = now.to_zoned_datetime(self.time_zone.clone()).date();
        [today, today.checked_sub(1.day()).ok()?]
            .into_iter()
            .filter_map(|day| {
                day.to_datetime(self.at)
                    .to_zoned_datetime(self.time_zone.clone())
                    .ok()
            })
            .map(|time| time.timestamp())
            .find(|time| *time <= now)
    }
}

/// Make the scheduled backups for as long as the server runs. One that was
/// missed is made up for.
pub async fn make_backups(state: Arc<AppState>) {
    loop {
        let pause = match make_due(&state, Timestamp::now()).await {
            Ok(()) => INTERVAL,
            Err(error) => {
                let reason = format!("{error:#}");
                tracing::error!(reason, "the scheduled backup failed");
                if let Err(error) = remember_failure(&state, Some(&reason)).await {
                    tracing::error!(%error, "cannot remember that");
                }
                PAUSE
            }
        };
        tokio::time::sleep(pause).await;
    }
}

/// Make a backup if one is due at `now`, and remove those that have had their
/// time.
pub async fn make_due(state: &AppState, now: Timestamp) -> anyhow::Result<()> {
    let Some(backups) = &state.backups else {
        return Ok(());
    };
    let Some(due) = backups.schedule.as_ref().and_then(|s| s.due(now)) else {
        return Ok(());
    };
    // Nobody misses an installation that is not set up yet.
    if state.pending_setup_code().await?.is_some() {
        return Ok(());
    }
    let done = |backup: &Backup| backup.manifest.created_at >= due;
    if super::list(&backups.dir).await?.iter().any(done) {
        return Ok(());
    }
    let backup = super::create(state, backups, true).await?;
    remember_failure(state, None).await?;
    tracing::info!(backup = backup.name(), "made a backup");
    for problem in &backup.manifest.problems {
        tracing::error!(problem, "the backup is incomplete");
    }
    remove_old(state, backups).await
}

/// Keep the newest backups without problems, as many as the schedule says,
/// and everything since. Only those the schedule made for this installation
/// are ever removed.
async fn remove_old(state: &AppState, backups: &Backups) -> anyhow::Result<()> {
    let keep = backups.schedule.as_ref().map_or(usize::MAX, |s| s.keep);
    let own = super::list(&backups.dir).await?.into_iter().filter(|b| {
        b.manifest.scheduled
            && b.manifest.operator_key_fingerprint == state.operator_key.fingerprint()
    });
    let mut good = 0;
    for backup in own {
        if good >= keep {
            super::remove(&backup.path)
                .await
                .with_context(|| format!("cannot remove the old backup {}", backup.name()))?;
            tracing::info!(backup = backup.name(), "removed an old backup");
        } else if backup.manifest.problems.is_empty() {
            good += 1;
        }
    }
    Ok(())
}

const FAILURE: &str = "backup_failure";

/// For the administrators, until a backup works again.
async fn remember_failure(state: &AppState, reason: Option<&str>) -> Result<(), sqlx::Error> {
    let query = match reason {
        Some(_) => {
            "INSERT INTO settings (key, value) VALUES ($1, $2)
             ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value"
        }
        None => "DELETE FROM settings WHERE key = $1 AND $2::jsonb IS NOT NULL",
    };
    sqlx::query(query)
        .bind(FAILURE)
        .bind(json!({ "at": strata_db::now(), "reason": reason }))
        .execute(&state.pool)
        .await?;
    Ok(())
}

/// When and why the schedule last failed, unless a backup worked since.
pub(crate) async fn failure(conn: &mut PgConnection) -> Result<Option<Value>, sqlx::Error> {
    sqlx::query_scalar("SELECT value FROM settings WHERE key = $1")
        .bind(FAILURE)
        .fetch_optional(conn)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_due_once_a_day() {
        let schedule = Schedule::new("02:30", "Europe/Berlin", 3).unwrap();
        let due = |now: &str| schedule.due(now.parse().unwrap()).unwrap().to_string();
        // Berlin is an hour ahead in winter, two in summer.
        assert_eq!(due("2027-01-02T01:30:00Z"), "2027-01-02T01:30:00Z");
        assert_eq!(due("2027-01-02T01:29:59Z"), "2027-01-01T01:30:00Z");
        assert_eq!(due("2027-07-02T12:00:00Z"), "2027-07-02T00:30:00Z");

        assert!(Schedule::new("2.30", "UTC", 3).is_err());
        assert!(Schedule::new("02:30", "Berlin", 3).is_err());
        assert!(Schedule::new("02:30", "UTC", 0).is_err());
    }
}
