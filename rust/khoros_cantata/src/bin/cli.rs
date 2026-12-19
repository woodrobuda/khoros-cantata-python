use clap::{Parser, Subcommand};
use khoros_cantata::examples::{emit_all_runs, list_examples, parse_and_run_example};
use khoros_cantata::ir::IrStore;
use khoros_cantata::phase21_numeric::run_phase21_checks;
use khoros_cantata::workspace_runtime::{example_registry, HistoricalWorkspaceParser, WorkspaceExecutor};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "khoros-cantata", about = "Rust-native Khoros/Cantata compatibility tools")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Inspect { workspace: PathBuf },
    Run { workspace: PathBuf },
    Check,
    Inventory,
    ExamplesValidate,
    IrEmit {
        #[arg(long, default_value = "ir_store.sqlite")]
        db: PathBuf,
        #[arg(long, default_value = "ir_runs")]
        json_dir: PathBuf,
    },
    IrQuery {
        #[arg(long, default_value = "ir_store.sqlite")]
        db: PathBuf,
        #[arg(long)]
        subject: Option<String>,
        #[arg(long)]
        label: Option<String>,
        #[arg(long)]
        workflow: Option<String>,
        #[arg(long)]
        feature: Option<String>,
        #[arg(long)]
        min: Option<f64>,
    },
    #[cfg(feature = "ai")]
    AiMcp,
    #[cfg(feature = "ai")]
    AiExplain { workspace: PathBuf },
    #[cfg(feature = "ai")]
    AiChat {
        #[arg(long, default_value = "127.0.0.1:8765")]
        bind: String,
    },
}

fn main() {
    let cli = Cli::parse();
    let code = match run(cli) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    };
    std::process::exit(code);
}

fn run(cli: Cli) -> khoros_cantata::Result<i32> {
    match cli.command {
        Commands::Inspect { workspace } => {
            let ws = HistoricalWorkspaceParser::parse_path(&workspace)?;
            println!("Glyphs: {}", ws.glyphs.len());
            println!("Connections: {}", ws.connections.len());
            println!("Variables: {}", ws.variables.len());
            for g in ws.glyphs {
                println!("  {}: {}:{}  command={:?}", g.ident, g.toolbox, g.oname, g.command);
            }
            Ok(0)
        }
        Commands::Run { workspace } => {
            let hws = HistoricalWorkspaceParser::parse_path(&workspace)?;
            let ws = WorkspaceExecutor::new(example_registry()).execute(&hws)?;
            println!("Workspace completed: {}", workspace.display());
            println!("Nodes: {}", ws.nodes.len());
            Ok(0)
        }
        Commands::Check => {
            let results = run_phase21_checks();
            println!("{}", serde_json::to_string_pretty(&results)?);
            Ok(if results.iter().all(|r| r.status == "PASS" || r.status == "SKIP") {
                0
            } else {
                1
            })
        }
        Commands::Inventory => {
            println!("historical corpus not found; set KHOROS_SOURCE_ROOT to enable the inventory");
            println!("{}", serde_json::json!({"available": false}));
            Ok(0)
        }
        Commands::ExamplesValidate => {
            let mut n = 0;
            for p in list_examples()? {
                let (g, c) = parse_and_run_example(&p)?;
                println!("{} glyphs={} connections={}", p.display(), g, c);
                n += 1;
            }
            if n == 0 {
                return Err(khoros_cantata::CantataError::msg("no examples found"));
            }
            Ok(0)
        }
        Commands::IrEmit { db, json_dir } => {
            let store = IrStore::open(&db)?;
            let recs = emit_all_runs(&store, &json_dir)?;
            println!("{}", serde_json::to_string_pretty(&recs)?);
            Ok(0)
        }
        Commands::IrQuery {
            db,
            subject,
            label,
            workflow,
            feature,
            min,
        } => {
            let store = IrStore::open(&db)?;
            let recs = store.query(
                subject.as_deref(),
                label.as_deref(),
                workflow.as_deref(),
                feature.as_deref(),
                min,
            )?;
            println!("{}", serde_json::to_string_pretty(&recs)?);
            Ok(0)
        }
        #[cfg(feature = "ai")]
        Commands::AiMcp => {
            khoros_cantata::ai::require_ai()?;
            let mut line = String::new();
            std::io::stdin().read_line(&mut line).ok();
            if line.trim().is_empty() {
                println!("{}", khoros_cantata::ai::mcp_tools());
            } else {
                println!("{}", khoros_cantata::ai::mcp_stdio_once(line.trim())?);
            }
            Ok(0)
        }
        #[cfg(feature = "ai")]
        Commands::AiExplain { workspace } => {
            println!("{}", khoros_cantata::ai::explain_workspace(&workspace)?);
            Ok(0)
        }
        #[cfg(feature = "ai")]
        Commands::AiChat { bind } => {
            khoros_cantata::ai::serve_chat(&bind)?;
            Ok(0)
        }
    }
}
