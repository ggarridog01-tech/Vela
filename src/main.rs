use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use iroh::{endpoint::presets, protocol::Router, Endpoint};
use iroh_blobs::{
    store::fs::FsStore,
    ticket::BlobTicket,
    BlobsProtocol,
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
    let endpoint = Endpoint::bind(presets::N0).await?;

    match cli.command {
        Commands::Send { path } => {
            let abs_path = tokio::fs::canonicalize(&path)
                .await
                .context("Ruta no encontrada")?;
            println!("Indexando y calculando hash BLAKE3 de {:?}...", abs_path);

            let tag = store.blobs().add_path(abs_path).await?;
            let _ = endpoint.online().await;
            let addr = endpoint.addr();
            let ticket = BlobTicket::new(addr, tag.hash, tag.format);

            let blobs = BlobsProtocol::new(&store, None);
            let router = Router::builder(endpoint)
                .accept(iroh_blobs::ALPN, blobs)
                .spawn();

            println!("\nListo para enviar.");
            println!("En la otra computadora ejecuta:\n\n  vela receive {}\n", ticket);
            println!("Presiona Ctrl+C cuando la transferencia haya finalizado.");
            tokio::signal::ctrl_c().await?;
            router.shutdown().await?;
        }
        Commands::Receive { ticket, output } => {
            let parsed = BlobTicket::from_str(&ticket).context("Ticket inválido")?;
            println!("Conectando P2P...");

            let downloader = store.downloader(&endpoint);
            downloader
                .download(parsed.hash(), Some(parsed.addr().id))
                .await?;

            let out_path = tokio::fs::canonicalize(&output)
                .await
                .unwrap_or(output)
                .join(parsed.hash().to_hex().to_string());

            store.blobs().export(parsed.hash(), out_path.clone()).await?;
            println!("Transferencia completada y verificada en: {:?}", out_path);
            endpoint.close().await;
        }
    }

    Ok(())
}
