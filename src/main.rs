use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use data_encoding::BASE64URL_NOPAD;
use iroh::{endpoint::presets, protocol::Router, Endpoint};
use iroh_blobs::{
    store::fs::FsStore,
    ticket::BlobTicket,
    BlobsProtocol,
};
use serde::{Deserialize, Serialize};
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

#[derive(Serialize, Deserialize)]
struct VelaPayload {
    name: String,
    blob_ticket: String,
}

impl VelaPayload {
    fn encode(&self) -> Result<String> {
        let json = serde_json::to_vec(self)?;
        Ok(format!("vela1{}", BASE64URL_NOPAD.encode(&json)))
    }

    fn decode(input: &str) -> Result<Self> {
        let raw = input
            .strip_prefix("vela1")
            .context("Formato de ticket inválido (debe empezar con 'vela1')")?;
        let bytes = BASE64URL_NOPAD
            .decode(raw.as_bytes())
            .context("Error al decodificar el ticket")?;
        let payload: Self = serde_json::from_slice(&bytes)?;
        Ok(payload)
    }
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

            let original_name = abs_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("archivo_recibido")
                .to_string();

            println!("Indexando '{}' y calculando hash BLAKE3...", original_name);

            let tag = store.blobs().add_path(abs_path).await?;
            let _ = endpoint.online().await;
            let addr = endpoint.addr();
            let blob_ticket = BlobTicket::new(addr, tag.hash, tag.format).to_string();

            let vela_ticket = VelaPayload {
                name: original_name,
                blob_ticket,
            }
            .encode()?;

            let blobs = BlobsProtocol::new(&store, None);
            let router = Router::builder(endpoint)
                .accept(iroh_blobs::ALPN, blobs)
                .spawn();

            println!("\nListo para enviar.");
            println!("En la otra computadora ejecuta:\n\n  vela receive {}\n", vela_ticket);
            println!("Presiona Ctrl+C cuando la transferencia haya finalizado.");
            tokio::signal::ctrl_c().await?;
            router.shutdown().await?;
        }
        Commands::Receive { ticket, output } => {
            let payload = VelaPayload::decode(&ticket)?;
            let parsed = BlobTicket::from_str(&payload.blob_ticket)
                .context("Ticket interno de blob inválido")?;

            println!("Conectando P2P para recibir '{}'...", payload.name);

            let downloader = store.downloader(&endpoint);
            downloader
                .download(parsed.hash(), Some(parsed.addr().id))
                .await?;

            tokio::fs::create_dir_all(&output).await?;
            let base_out = tokio::fs::canonicalize(&output)
                .await
                .unwrap_or(output);

            // Sanitizar el nombre recibido para evitar rutas maliciosas (path traversal)
            let safe_name = std::path::Path::new(&payload.name)
                .file_name()
                .unwrap_or_else(|| std::ffi::OsStr::new("archivo_recibido"));

            let out_path = base_out.join(safe_name);

            store.blobs().export(parsed.hash(), out_path.clone()).await?;
            println!("Transferencia completada y verificada en: {:?}", out_path);
            endpoint.close().await;
        }
    }

    Ok(())
}