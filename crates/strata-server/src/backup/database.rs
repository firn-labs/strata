//! PostgreSQL's own tools, which know best how to write a database down and
//! read it again.

use std::path::Path;
use std::process::Stdio;

use anyhow::{Context, ensure};
use percent_encoding::percent_decode_str;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};
use url::Url;

use super::SCHEMAS;

/// How the tools reach the database.
pub(super) struct Tools {
    connection: Vec<(&'static str, String)>,
}

impl Tools {
    /// The password goes into the environment: everybody on the machine can
    /// see the arguments of a program.
    pub fn new(database_url: &str) -> anyhow::Result<Self> {
        let url = Url::parse(database_url).context("DATABASE_URL is not a URL")?;
        let decoded = |text: &str| -> anyhow::Result<String> {
            Ok(percent_decode_str(text).decode_utf8()?.into_owned())
        };
        let mut connection = vec![
            ("PGUSER", decoded(url.username())?),
            ("PGPASSWORD", decoded(url.password().unwrap_or(""))?),
            ("PGDATABASE", decoded(url.path().trim_start_matches('/'))?),
            (
                "PGHOST",
                decoded(
                    url.host_str()
                        .unwrap_or("")
                        .trim_matches(|c| matches!(c, '[' | ']')),
                )?,
            ),
            (
                "PGPORT",
                url.port().map(|p| p.to_string()).unwrap_or_default(),
            ),
        ];
        for (key, value) in url.query_pairs() {
            let name = match &*key {
                "host" => "PGHOST",
                "port" => "PGPORT",
                "user" => "PGUSER",
                "password" => "PGPASSWORD",
                "dbname" => "PGDATABASE",
                "sslmode" | "ssl-mode" => "PGSSLMODE",
                "sslrootcert" | "ssl-root-cert" | "ssl-ca" => "PGSSLROOTCERT",
                "sslcert" | "ssl-cert" => "PGSSLCERT",
                "sslkey" | "ssl-key" => "PGSSLKEY",
                _ => continue,
            };
            connection.push((name, value.into_owned()));
        }
        connection.retain(|(_, value)| !value.is_empty());
        Ok(Self { connection })
    }

    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        // What is in our environment besides is not for them: it has the
        // operator key in it.
        let passed_on = std::env::vars_os().filter(|(name, _)| {
            let name = name.to_string_lossy();
            name == "PATH" || name.starts_with("PG")
        });
        command
            .env_clear()
            .envs(passed_on)
            .envs(self.connection.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        command
    }

    /// Write the database down as it is in `snapshot`.
    pub async fn dump(&self, snapshot: &str, to: &Path) -> anyhow::Result<()> {
        let mut command = self.command("pg_dump");
        command
            .args(["--format=custom", "--no-owner", "--no-privileges"])
            // It is in the server's schema, but not part of it.
            .arg("--extension=pg_trgm")
            .args(SCHEMAS.map(|schema| format!("--schema={schema}")))
            .arg(format!("--snapshot={snapshot}"))
            .arg("--file")
            .arg(to);
        let child = command.spawn().context(
            "cannot run pg_dump; install the PostgreSQL client, at least as new as the database",
        )?;
        finished(child, "pg_dump").await
    }

    /// Put `dump` in the place of what is there, and then do `afterwards`:
    /// all of it, or nothing.
    pub async fn load(&self, dump: &Path, afterwards: &str) -> anyhow::Result<()> {
        let mut reader = self
            .command("pg_restore")
            .args(["--no-owner", "--no-privileges", "--file=-"])
            .arg(dump)
            .stdout(Stdio::piped())
            .spawn()
            .context("cannot run pg_restore; install the PostgreSQL client")?;
        let mut writer = self
            .command("psql")
            .args(["--no-psqlrc", "--quiet", "--set=ON_ERROR_STOP=1"])
            .stdin(Stdio::piped())
            .spawn()
            .context("cannot run psql; install the PostgreSQL client")?;
        let mut script = reader.stdout.take().context("pg_restore has no output")?;
        let mut sql = writer.stdin.take().context("psql has no input")?;

        // `COMMIT` is only sent once everything was read without an error.
        // Until then, the end of the connection undoes it all.
        let feed = async move {
            let old = SCHEMAS.map(|schema| format!("DROP SCHEMA IF EXISTS {schema} CASCADE;"));
            let begin = format!(
                "SET client_min_messages = warning;\nBEGIN;\n{}\n",
                old.join("\n")
            );
            // If psql stops early, writing fails; its message says why.
            let _ = sql.write_all(begin.as_bytes()).await;
            let _ = tokio::io::copy(&mut script, &mut sql).await;
            // pg_restore must end even if nobody reads on.
            drop(script);
            finished(reader, "pg_restore").await?;
            let end = format!("\n{afterwards}\nCOMMIT;\n");
            let _ = sql.write_all(end.as_bytes()).await;
            let _ = sql.shutdown().await;
            anyhow::Ok(())
        };
        let (fed, loaded) = tokio::join!(feed, finished(writer, "psql"));
        loaded?;
        fed
    }
}

/// Wait for `child`; if it failed, with what it said about it.
async fn finished(mut child: Child, program: &str) -> anyhow::Result<()> {
    let mut complaints = String::new();
    if let Some(stderr) = child.stderr.take() {
        // Read on to the end, or a talkative program would wait for us.
        let mut bytes = Vec::new();
        let mut stderr = stderr;
        stderr.read_to_end(&mut bytes).await?;
        complaints = String::from_utf8_lossy(&bytes).trim().to_owned();
    }
    let status = child.wait().await?;
    ensure!(status.success(), "{program} failed: {complaints}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(tools: &Tools, name: &str) -> Option<String> {
        // The last one wins, as in an environment.
        let mut found = tools.connection.iter().rev();
        found
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.clone())
    }

    #[test]
    fn understands_database_urls() {
        let tools = Tools::new("postgres://strata:p%40ss%2Fword@db:5433/main?sslmode=require")
            .expect("a URL");
        assert_eq!(value(&tools, "PGHOST").as_deref(), Some("db"));
        assert_eq!(value(&tools, "PGPORT").as_deref(), Some("5433"));
        assert_eq!(value(&tools, "PGPASSWORD").as_deref(), Some("p@ss/word"));
        assert_eq!(value(&tools, "PGDATABASE").as_deref(), Some("main"));
        assert_eq!(value(&tools, "PGSSLMODE").as_deref(), Some("require"));

        let socket = Tools::new("postgres://strata@localhost/strata?host=/run/postgresql").unwrap();
        assert_eq!(value(&socket, "PGHOST").as_deref(), Some("/run/postgresql"));
        assert_eq!(value(&socket, "PGPASSWORD"), None);
    }
}
