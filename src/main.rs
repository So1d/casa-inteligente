//! Simulador de automação residencial: Home Assistant + MQTT + planta baixa
//! no navegador. O Rust é a ponte entre o protocolo (MQTT) e a interface.

mod app;
mod mqtt;
mod state;
mod web;

use std::sync::Arc;

use tokio::net::TcpListener;
use tracing::info;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_target(false)
        .compact()
        .init();

    let mqtt_host = std::env::var("MQTT_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let mqtt_port = std::env::var("MQTT_PORT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1883);
    let http_addr = std::env::var("HTTP_ADDR").unwrap_or_else(|_| "0.0.0.0:3030".into());

    let app = app::App::new();
    tokio::spawn(mqtt::run(Arc::clone(&app), mqtt_host.clone(), mqtt_port));

    let listener = TcpListener::bind(&http_addr)
        .await
        .unwrap_or_else(|error| panic!("não consegui abrir {http_addr}: {error}"));

    info!("planta baixa em http://{http_addr}");
    info!("broker MQTT esperado em {mqtt_host}:{mqtt_port}");

    axum::serve(listener, web::router(app))
        .await
        .expect("servidor HTTP falhou");
}
