//! Simulador de automação residencial: Home Assistant + MQTT + planta baixa
//! no navegador. O Rust é a ponte entre o protocolo (MQTT) e a interface.

mod app;
mod mqtt;
mod state;
mod web;

use std::sync::Arc;

use tokio::net::TcpListener;
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_target(false)
        .compact()
        .init();

    let mqtt_host = std::env::var("MQTT_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let mqtt_port = match std::env::var("MQTT_PORT") {
        Ok(value) => match value.parse::<u16>() {
            Ok(port) => port,
            Err(error) => {
                warn!("MQTT_PORT inválida ({value}): {error}; usando 1883");
                1883
            }
        },
        Err(_) => 1883,
    };
    let http_addr = std::env::var("HTTP_ADDR").unwrap_or_else(|_| "0.0.0.0:3030".into());

    let app = app::App::new();
    let mqtt_task = tokio::spawn(mqtt::run(Arc::clone(&app), mqtt_host.clone(), mqtt_port));

    let listener = TcpListener::bind(&http_addr).await?;

    info!("planta baixa em http://{http_addr}");
    info!("broker MQTT esperado em {mqtt_host}:{mqtt_port}");

    axum::serve(listener, web::router(Arc::clone(&app)))
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    info!("encerrando");
    mqtt_task.abort();
    app.disconnect_mqtt().await;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            warn!("não consegui escutar Ctrl-C: {error}");
        }
    };

    #[cfg(unix)]
    {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut terminate) => {
                tokio::select! {
                    _ = ctrl_c => {},
                    _ = terminate.recv() => {},
                }
            }
            Err(error) => {
                warn!("não consegui escutar SIGTERM: {error}");
                ctrl_c.await;
            }
        }
    }

    #[cfg(not(unix))]
    {
        ctrl_c.await;
    }
}
