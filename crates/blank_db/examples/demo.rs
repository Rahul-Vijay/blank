use blank_db::{Database, DbConfig, MigrationProposal, Outcome};
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 1 {
        println!("usage: demo <new folder>");
        std::process::exit(2);
    }
    let folder = PathBuf::from(&args[0]);
    if folder.exists() {
        match std::fs::read_dir(&folder) {
            Ok(mut entries) => {
                if entries.next().is_some() {
                    println!(
                        "FAIL {} already holds something. Give a folder that does not exist yet.",
                        folder.display()
                    );
                    std::process::exit(1);
                }
            }
            Err(error) => {
                println!("FAIL read {}: {error:#}", folder.display());
                std::process::exit(1);
            }
        }
    }
    if let Err(error) = run(folder.clone()) {
        println!("FAIL {error:#}");
        std::process::exit(1);
    }
    println!("Sample workspace is ready in {}", folder.display());
}

fn run(folder: PathBuf) -> anyhow::Result<()> {
    let install_dir = DbConfig::for_app("dev.blank.app")?.install_dir;
    let db = Database::start(DbConfig {
        install_dir,
        state_dir: folder,
    })?;

    let work = db.block_on(async {
        let migration = match db
            .propose_migration(
                "ai",
                "Set up leads, jobs and invoices",
                include_str!("demo/workspace.sql"),
                include_str!("demo/undo.sql"),
            )
            .await?
        {
            MigrationProposal::Recorded(migration) => migration,
            MigrationProposal::Refused(report) => anyhow::bail!(
                "{}",
                report
                    .problem()
                    .unwrap_or_else(|| "the structure was refused".to_string())
            ),
        };
        let changes = migration.preview.changes.len();
        match db.apply_migration(migration.id, "owner").await? {
            Outcome::Done => {}
            Outcome::Failed(reason) => anyhow::bail!("{reason}"),
        }
        println!("Structure: applied, {changes} changes");

        sqlx::raw_sql(include_str!("demo/rows.sql"))
            .execute(db.org())
            .await?;
        println!("Rows: loaded");

        let lists = db.lists().await?;
        let line = lists
            .iter()
            .map(|list| {
                let count = list
                    .count
                    .map(|count| count.to_string())
                    .unwrap_or_else(|| "?".to_string());
                format!("{} {count}", list.name)
            })
            .collect::<Vec<_>>()
            .join(", ");
        println!("Lists: {line}");
        Ok::<_, anyhow::Error>(())
    });

    match work {
        Ok(()) => db.stop(),
        Err(error) => {
            let _ = db.stop();
            Err(error)
        }
    }
}
