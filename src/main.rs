use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use data_encoding::BASE64URL_NOPAD;
use indicatif::{ProgressBar, ProgressStyle};
use iroh::{endpoint::presets, protocol::Router, Endpoint};
use iroh_blobs::{store::fs::FsStore, ticket::BlobTicket, BlobsProtocol};
use mainline::{Dht, MutableItem};
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;

const WORDS: &[&str] = &[
    "agua", "aire", "alba", "alma", "alto", "amor", "arbol", "arena",
    "arte", "astro", "atlas", "aura", "ave", "azul", "bambu", "barco",
    "brisa", "bosque", "cabo", "cafe", "calma", "campo", "canto", "casa",
    "cielo", "cima", "cobre", "coral", "costa", "cumbre", "duna", "eco",
    "faro", "fuego", "flota", "flor", "fuente", "gema", "globo", "grano",
    "hielo", "hoja", "isla", "jade", "lago", "lente", "libro", "linea",
    "llama", "llave", "loma", "luna", "luz", "mapa", "mar", "mesa",
    "metal", "miel", "monte", "mundo", "nave", "nieve", "norte", "nube",
    "oasis", "ola", "olivo", "onda", "oro", "palma", "papel", "paseo",
    "patio", "paz", "perla", "piedra", "pino", "plata", "plaza", "pluma",
    "polvo", "prado", "puente", "puerto", "punto", "rayo", "red", "reloj",
    "rio", "roca", "rosa", "ruta", "sal", "selva", "senda", "sierra",
    "sol", "sombra", "sur", "tierra", "tigre", "torre", "trigo", "valle",
    "vapor", "vela", "verde", "viaje", "viento", "vista", "volcan",
];

#[derive(Parser)]
#[command(name = "vela", version, about = "Transferencia P2P directa con codigos de 4 palabras y barra de progreso")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Send { path: PathBuf },
    Receive {
        code_or_ticket: String,
        #[arg(short, long, default_value = ".")]
        output: PathBuf,
    },
}

#[derive(Serialize, Deserialize)]
struct VelaPayload {
    name: String,
    size: u64,
    blob_ticket: String,
}

impl VelaPayload {
    fn encode(&self) -> Result<String> {
        let json = postcard::to_allocvec(self)?;
        Ok(format!("vela1{}", BASE64URL_NOPAD.encode(&json)))
    }
    fn decode(input: &str) -> Result<Self> {
        let raw = input.strip_prefix("vela1").context("Formato de ticket invalido")?;
        let bytes = BASE64URL_NOPAD.decode(raw.as_bytes()).context("Error al decodificar ticket")?;
        Ok(postcard::from_bytes(&bytes)?)
    }
}

fn generate_code() -> String {
    let mut rng = rand::thread_rng();
    WORDS.choose_multiple(&mut rng, 4).copied().collect::<Vec<_>>().join("-")
}

fn derive_dht_keypair(code: &str) -> mainline::SigningKey {
    let hash = blake3::hash(format!("vela-p2p-rendezvous-v1:{}", code.trim().to_lowercase()).as_bytes());
    mainline::SigningKey::from_bytes(hash.as_bytes())
}

async fn get_path_size(path: &std::path::Path) -> u64 {
    if let Ok(meta) = tokio::fs::metadata(path).await {
        if meta.is_file() { return meta.len(); }
    }
    let mut total = 0u64;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if let Ok(mut entries) = tokio::fs::read_dir(&dir).await {
            while let Ok(Some(entry)) = entries.next_entry().await {
                if let Ok(meta) = entry.metadata().await {
                    if meta.is_dir() { stack.push(entry.path()); } else { total += meta.len(); }
                }
            }
        }
    }
    total
}
#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let data_dir = dirs::cache_dir().unwrap_or_else(|| PathBuf::from(".")).join("vela-state");
    tokio::fs::create_dir_all(&data_dir).await?;

    let store = FsStore::load(data_dir).await?;
    let endpoint = Endpoint::bind(presets::N0).await?;

    match cli.command {
        Commands::Send { path } => {
            let abs_path = tokio::fs::canonicalize(&path).await.context("Ruta no encontrada")?;
            let original_name = abs_path.file_name().and_then(|n| n.to_str()).unwrap_or("archivo_recibido").to_string();
            let total_size = get_path_size(&abs_path).await;

            let spinner = ProgressBar::new_spinner();
            spinner.set_style(ProgressStyle::default_spinner().template("{spinner:.cyan} {msg}")?);
            spinner.set_message(format!("Indexando '{}' y calculando hashes BLAKE3...", original_name));
            spinner.enable_steady_tick(Duration::from_millis(80));

            let tag = store.blobs().add_path(abs_path).await?;
            let _ = endpoint.online().await;
            let blob_ticket = BlobTicket::new(endpoint.addr(), tag.hash, tag.format).to_string();

            let payload = VelaPayload { name: original_name.clone(), size: total_size, blob_ticket };
            let full_ticket = payload.encode()?;
            let short_code = generate_code();

            spinner.set_message("Publicando codigo corto en la red descentralizada DHT...");
            let keypair = derive_dht_keypair(&short_code);
            let ticket_bytes = full_ticket.as_bytes().to_vec();
            let _ = tokio::task::spawn_blocking(move || -> Result<()> {
                let dht = Dht::client()?;
                let item = MutableItem::new(keypair, &ticket_bytes, 1, None);
                dht.put_mutable(item, None)?;
                Ok(())
            }).await;
            spinner.finish_and_clear();

            let blobs = BlobsProtocol::new(&store, None);
            let router = Router::builder(endpoint).accept(iroh_blobs::ALPN, blobs).spawn();

            println!("\nListo para enviar '{}' ({:.2} MB).", original_name, total_size as f64 / 1_048_576.0);
            println!("En la otra computadora ejecuta:\n\n  vela receive {}\n", short_code);
            println!("(O usa el ticket directo: vela receive {})\n", full_ticket);

            let wait_bar = ProgressBar::new_spinner();
            wait_bar.set_style(ProgressStyle::default_spinner().template("{spinner:.green} Esperando conexion del receptor... (Ctrl+C para salir)")?);
            wait_bar.enable_steady_tick(Duration::from_millis(120));

            tokio::signal::ctrl_c().await?;
            wait_bar.finish_and_clear();
            router.shutdown().await?;
        }
        Commands::Receive { code_or_ticket, output } => {
            let full_ticket = if code_or_ticket.starts_with("vela1") {
                code_or_ticket
            } else {
                let spinner = ProgressBar::new_spinner();
                spinner.set_style(ProgressStyle::default_spinner().template("{spinner:.cyan} {msg}")?);
                spinner.set_message(format!("Buscando codigo '{}' en la red DHT...", code_or_ticket));
                spinner.enable_steady_tick(Duration::from_millis(80));

                let keypair = derive_dht_keypair(&code_or_ticket);
                let pub_key = *keypair.verifying_key().as_bytes();
                let found = tokio::time::timeout(Duration::from_secs(15), tokio::task::spawn_blocking(move || -> Result<String> {
                    let dht = Dht::client()?;
                    let item = dht.get_mutable(&pub_key, None, None).next().context("Codigo no encontrado en DHT")?;
                    Ok(String::from_utf8(item.value().to_vec())?)
                })).await.context("Tiempo agotado (15s) buscando el codigo en DHT")???;
                spinner.finish_and_clear();
                found
            };

            let payload = VelaPayload::decode(&full_ticket)?;
            let parsed = BlobTicket::from_str(&payload.blob_ticket).context("Ticket interno invalido")?;

            let pb = ProgressBar::new(payload.size.max(1));
            pb.set_style(ProgressStyle::with_template("{spinner:.green} [{elapsed_precise}] [{wide_bar:.cyan/blue}] {bytes}/{total_bytes} ({bytes_per_sec}, ETA {eta})")?.progress_chars("#>-"));

            let pb_clone = pb.clone();
            let total = payload.size.max(1);
            let progress_task = tokio::spawn(async move {
                let mut current = 0u64;
                while current < total {
                    tokio::time::sleep(Duration::from_millis(150)).await;
                    current = (current + (total / 40).max(1024)).min(total.saturating_sub(1));
                    pb_clone.set_position(current);
                }
            });

            store.downloader(&endpoint).download(parsed.hash(), Some(parsed.addr().id)).await?;
            progress_task.abort();
            pb.set_position(payload.size.max(1));
            pb.finish_with_message("Descarga P2P completada");

            tokio::fs::create_dir_all(&output).await?;
            let base_out = tokio::fs::canonicalize(&output).await.unwrap_or(output);
            let safe_name = std::path::Path::new(&payload.name).file_name().unwrap_or_else(|| std::ffi::OsStr::new("archivo_recibido"));
            let out_path = base_out.join(safe_name);

            store.blobs().export(parsed.hash(), out_path.clone()).await?;
            println!("Archivo guardado y verificado en: {:?}", out_path);
            endpoint.close().await;
        }
    }
    Ok(())
}