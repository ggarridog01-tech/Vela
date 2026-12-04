use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use iroh::{
    blobs::{
        export::{ExportFormat, ExportMode},
        net_protocol::Blobs,
        rpc::client::blobs::WrapOption,
        store::fs::Store as FsStore,
        ticket::BlobTicket,
        util::SetTagOption,
    },
    net::Endpoint,
    protocol::Router,
};
use std::path::PathBuf;
use std::str::FromStr;

#[derive(Parser)]
#[command(name = "vela", version, about = "Transferencia de archivos P2P directa y cifrada")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Send { path: PathBuf },
    Receive {
        ticket: String,
        #[arg(short, long, default_value = ".")]
        output: PathBuf,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let data_dir = dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("vela-state");
    tokio::fs::create_dir_all(&data_dir).await?;

    let store = FsStore::load(data_dir).await?;
    let endpoint = Endpoint::builder().discovery_n0().bind().await?;
    let blobs = Blobs::builder(store).build(&endpoint);

    let router = Router::builder(endpoint)
        .accept(iroh::blobs::ALPN, blobs.clone())
        .spawn()
        .await?;

    let client = blobs.client();

    match cli.command {
        Commands::Send { path } => {
            let abs_path = tokio::fs::canonicalize(&path)
                .await
                .context("Ruta no encontrada")?;
            println!("Indexando {:?}...", abs_path);

            let import_res = client
                .add_from_path(abs_path, true, SetTagOption::Auto, WrapOption::NoWrap)
                .await?
                .finish()
                .await?;

            let node_addr = router.endpoint().node_addr().await?;
            let ticket = BlobTicket::new(node_addr, import_res.hash, import_res.format)?;

            println!("\nListo para enviar.");
            println!("En la otra computadora ejecuta:\n\n  vela receive {}\n", ticket);
            tokio::signal::ctrl_c().await?;
        }
        Commands::Receive { ticket, output } => {
            let parsed = BlobTicket::from_str(&ticket).context("Ticket inválido")?;
            println!("Conectando P2P...");

            client
                .download(parsed.hash(), parsed.node_addr().clone())
                .await?
                .finish()
                .await?;

            let out_path = tokio::fs::canonicalize(&output)
                .await
                .unwrap_or(output)
                .join(parsed.hash().to_hex().to_string());

            client
                .export(
                    parsed.hash(),
                    out_path.clone(),
                    ExportFormat::Blob,
                    ExportMode::Copy,
                )
                .await?
                .finish()
                .await?;

            println!("Transferencia completada en: {:?}", out_path);
        }
    }

    router.shutdown().await?;
    Ok(())
}
