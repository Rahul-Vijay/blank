use anyhow::Context;
use postgresql_embedded::{PostgreSQL, SettingsBuilder, Status, VersionReq};
use rand::RngExt;
use rand::distr::Alphanumeric;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions, PgSslMode};
use sqlx::{AssertSqlSafe, PgPool};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::runtime::Runtime;

/// The newest PostgreSQL 17 release available from the server archive.
const POSTGRESQL_VERSION: &str = "=17.12.0";
const SUPERUSER: &str = "postgres";

/// Where the database lives on disk.
pub struct DbConfig {
    /// The PostgreSQL programs (downloaded once, shared by every run).
    pub install_dir: PathBuf,
    /// This workspace's own files: `data/` (the cluster) and the superuser password file.
    pub state_dir: PathBuf,
}

impl DbConfig {
    /// The normal locations for an app id such as "dev.blank.app":
    /// `<dirs::data_dir()>/<app_id>/postgres` and `<dirs::data_dir()>/<app_id>/workspace`.
    pub fn for_app(app_id: &str) -> anyhow::Result<Self> {
        let data_dir = dirs::data_dir().context("find the user data directory")?;
        let app_dir = data_dir.join(app_id);
        Ok(Self {
            install_dir: app_dir.join("postgres"),
            state_dir: app_dir.join("workspace"),
        })
    }
}

/// A running local PostgreSQL server and the two ways into it. Cheap to clone.
#[derive(Clone)]
pub struct Database {
    inner: Arc<Inner>,
}

struct Inner {
    runtime: Runtime,
    postgresql: Mutex<Option<PostgreSQL>>,
}

impl Database {
    /// Starts the server (downloading and initialising it on first run), prepares the
    /// database and roles, and connects. Blocks the calling thread until ready.
    /// Must not be called from inside a Tokio runtime.
    pub fn start(config: DbConfig) -> anyhow::Result<Database> {
        if tokio::runtime::Handle::try_current().is_ok() {
            anyhow::bail!("Database::start must not be called from inside a Tokio runtime");
        }

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("blank-db")
            .enable_all()
            .build()
            .context("start the database runtime")?;

        let DbConfig {
            install_dir,
            state_dir,
        } = config;
        std::fs::create_dir_all(&state_dir)
            .with_context(|| format!("create {}", state_dir.display()))?;
        std::fs::create_dir_all(&install_dir)
            .with_context(|| format!("create {}", install_dir.display()))?;

        let password_file = state_dir.join("superuser.pwd");
        let password = load_or_create_password(&password_file)?;
        let data_dir = state_dir.join("data");

        let settings = SettingsBuilder::new()
            .version(VersionReq::parse(POSTGRESQL_VERSION)?)
            .installation_dir(install_dir)
            .data_dir(&data_dir)
            .password_file(&password_file)
            .host("127.0.0.1")
            .port(0)
            .username(SUPERUSER)
            .password(&password)
            .temporary(false)
            .config("listen_addresses", "127.0.0.1")
            .build();

        let superuser_password = password;
        let postgresql = runtime.block_on(async move {
            let mut postgresql = PostgreSQL::new(settings);
            tracing::info!("Preparing local Postgres server");
            postgresql
                .setup()
                .await
                .context("set up local Postgres server")?;

            if data_dir.join("postmaster.pid").exists() {
                tracing::info!("Stopping an earlier Postgres server for this data folder");
                let _ = postgresql.stop().await;
            }

            tracing::info!("Starting local Postgres server");
            postgresql
                .start()
                .await
                .context("start local Postgres server")?;
            tracing::info!(
                port = postgresql.settings().port,
                "Local Postgres server is running"
            );

            prepare_database(&postgresql, &superuser_password).await?;
            Ok::<_, anyhow::Error>(postgresql)
        })?;

        Ok(Database {
            inner: Arc::new(Inner {
                runtime,
                postgresql: Mutex::new(Some(postgresql)),
            }),
        })
    }

    /// Closes the pools and stops the server. Also attempted when the last clone is dropped.
    pub fn stop(&self) -> anyhow::Result<()> {
        self.inner.stop()
    }
}

impl Inner {
    fn stop(&self) -> anyhow::Result<()> {
        let postgresql = self.postgresql.lock().unwrap().take();
        let Some(postgresql) = postgresql else {
            return Ok(());
        };
        if tokio::runtime::Handle::try_current().is_ok() {
            drop(postgresql);
            return Ok(());
        }
        self.runtime.block_on(async move {
            if postgresql.status() == Status::Started {
                postgresql
                    .stop()
                    .await
                    .context("stop local Postgres server")?;
            }
            Ok::<_, anyhow::Error>(())
        })?;
        tracing::info!("Stopped local Postgres server");
        Ok(())
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

fn load_or_create_password(path: &Path) -> anyhow::Result<String> {
    match std::fs::read_to_string(path) {
        Ok(password) => Ok(password.trim().to_string()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let password = random_password();
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options
                .open(path)
                .with_context(|| format!("create {}", path.display()))?;
            file.write_all(password.as_bytes())
                .with_context(|| format!("write {}", path.display()))?;
            Ok(password)
        }
        Err(error) => Err(error).with_context(|| format!("read {}", path.display())),
    }
}

fn random_password() -> String {
    rand::rng()
        .sample_iter(&Alphanumeric)
        .take(32)
        .map(char::from)
        .collect()
}

async fn prepare_database(postgresql: &PostgreSQL, superuser_password: &str) -> anyhow::Result<()> {
    let port = postgresql.settings().port;
    tracing::info!("Preparing the blank database and its roles");

    let admin = connect_superuser(port, "postgres", superuser_password)
        .await
        .context("connect to local Postgres server as superuser")?;
    let result = prepare_roles_and_database(&admin).await;
    admin.close().await;
    result?;

    let app_admin = connect_superuser(port, "blank", superuser_password)
        .await
        .context("connect to the blank database as superuser")?;
    let result = prepare_schemas(&app_admin).await;
    app_admin.close().await;
    result?;

    tracing::info!("Prepared the blank database and its roles");
    Ok(())
}

async fn connect_superuser(
    port: u16,
    database: &str,
    superuser_password: &str,
) -> Result<PgPool, sqlx::Error> {
    let options = PgConnectOptions::new_without_pgpass()
        .host("127.0.0.1")
        .port(port)
        .username(SUPERUSER)
        .password(superuser_password)
        .database(database)
        .ssl_mode(PgSslMode::Disable);
    PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
}

async fn prepare_roles_and_database(admin: &PgPool) -> anyhow::Result<()> {
    sqlx::query(
        "DO $$ BEGIN \
           IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'blank_core') THEN \
             CREATE ROLE blank_core LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION; \
           END IF; \
           IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'org') THEN \
             CREATE ROLE org LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION; \
           END IF; \
         END $$",
    )
    .execute(admin)
    .await
    .context("create the blank_core and org roles")?;

    let core_password = random_password();
    let org_password = random_password();
    sqlx::query(AssertSqlSafe(format!(
        "ALTER ROLE blank_core WITH LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION PASSWORD '{core_password}'"
    )))
    .execute(admin)
    .await
    .context("set the blank_core password")?;
    sqlx::query(AssertSqlSafe(format!(
        "ALTER ROLE org WITH LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION PASSWORD '{org_password}'"
    )))
    .execute(admin)
    .await
    .context("set the org password")?;

    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname = 'blank')")
            .fetch_one(admin)
            .await
            .context("check for the blank database")?;
    if !exists {
        sqlx::query("CREATE DATABASE blank OWNER blank_core")
            .execute(admin)
            .await
            .context("create the blank database")?;
    }
    sqlx::query("ALTER DATABASE blank OWNER TO blank_core")
        .execute(admin)
        .await
        .context("set the blank database owner")?;
    sqlx::query("REVOKE ALL ON DATABASE blank FROM PUBLIC")
        .execute(admin)
        .await
        .context("revoke public rights on the blank database")?;
    sqlx::query("GRANT CONNECT ON DATABASE blank TO org")
        .execute(admin)
        .await
        .context("allow org to connect to the blank database")?;

    Ok(())
}

async fn prepare_schemas(admin: &PgPool) -> anyhow::Result<()> {
    sqlx::query("REVOKE ALL ON SCHEMA public FROM PUBLIC")
        .execute(admin)
        .await
        .context("revoke public rights on schema public")?;
    sqlx::query("CREATE SCHEMA IF NOT EXISTS blank_core AUTHORIZATION blank_core")
        .execute(admin)
        .await
        .context("create schema blank_core")?;
    sqlx::query("ALTER SCHEMA blank_core OWNER TO blank_core")
        .execute(admin)
        .await
        .context("set the blank_core schema owner")?;
    sqlx::query("CREATE SCHEMA IF NOT EXISTS org AUTHORIZATION org")
        .execute(admin)
        .await
        .context("create schema org")?;
    sqlx::query("ALTER SCHEMA org OWNER TO org")
        .execute(admin)
        .await
        .context("set the org schema owner")?;
    sqlx::query("ALTER ROLE blank_core IN DATABASE blank SET search_path = blank_core")
        .execute(admin)
        .await
        .context("set the blank_core search path")?;
    sqlx::query("ALTER ROLE org IN DATABASE blank SET search_path = org")
        .execute(admin)
        .await
        .context("set the org search path")?;
    Ok(())
}
