//! Servidor HTTP (planta baixa) e WebSocket (sincronização em tempo real com
//! o navegador). Sem Node, sem CDN. Os arquivos em `static/` são servidos
//! direto do disco a cada requisição: editar e dar F5, sem recompilar.

use std::sync::Arc;

use axum::{
    Router,
    extract::{
        State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::header,
    response::IntoResponse,
    routing::get,
};
use tokio::sync::broadcast::error::RecvError;
use tracing::{info, warn};

use crate::app::App;
use crate::state::{ClientMessage, ServerMessage};

const INDEX_HTML: &str = include_str!("../static/index.html");
const APP_JS: &str = include_str!("../static/app.js");
const STYLE_CSS: &str = include_str!("../static/style.css");

/// Pasta servida ao vivo; os `const` acima são só fallback se faltar no disco.
const STATIC_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/static");

pub fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/app.js", get(app_js))
        .route("/style.css", get(style_css))
        .route("/ws", get(websocket))
        .with_state(app)
}

async fn index() -> impl IntoResponse {
    serve_static("index.html", "text/html; charset=utf-8", INDEX_HTML).await
}

async fn app_js() -> impl IntoResponse {
    serve_static("app.js", "text/javascript; charset=utf-8", APP_JS).await
}

async fn style_css() -> impl IntoResponse {
    serve_static("style.css", "text/css; charset=utf-8", STYLE_CSS).await
}

/// Lê `static/<arquivo>` do disco; se falhar, usa a cópia embutida no binário.
async fn serve_static(
    file: &str,
    content_type: &'static str,
    fallback: &'static str,
) -> impl IntoResponse {
    let path = format!("{STATIC_DIR}/{file}");
    let body = match tokio::fs::read_to_string(&path).await {
        Ok(body) => body,
        Err(_) => fallback.to_string(),
    };
    ([(header::CONTENT_TYPE, content_type)], body)
}

async fn websocket(upgrade: WebSocketUpgrade, State(app): State<Arc<App>>) -> impl IntoResponse {
    upgrade.on_upgrade(move |socket| handle_socket(socket, app))
}

async fn handle_socket(mut socket: WebSocket, app: Arc<App>) {
    info!("navegador conectado via WebSocket");
    let mut events = app.subscribe();

    // Snapshot inicial: um F5 (ou uma aba nova) mostra o estado real, e não
    // uma tela vazia.
    let snapshot = ServerMessage::State {
        state: app.snapshot().await,
        origin: "conexao".into(),
    };
    if send(&mut socket, &snapshot).await.is_err() {
        return;
    }

    loop {
        tokio::select! {
            message = socket.recv() => match message {
                Some(Ok(Message::Text(text))) => handle_client(&app, text.as_str()).await,
                Some(Ok(Message::Close(_))) | None => break,
                Some(Err(error)) => {
                    warn!("erro no WebSocket: {error}");
                    break;
                }
                _ => {}
            },
            event = events.recv() => match event {
                Ok(message) => {
                    if send(&mut socket, &message).await.is_err() {
                        break;
                    }
                }
                Err(RecvError::Lagged(skipped)) => {
                    warn!("navegador atrasado; reenviando estado ({skipped} mensagens perdidas)");
                    let snapshot = ServerMessage::State {
                        state: app.snapshot().await,
                        origin: "ressincronizacao".into(),
                    };
                    if send(&mut socket, &snapshot).await.is_err() {
                        break;
                    }
                }
                Err(RecvError::Closed) => break,
            },
        }
    }

    info!("navegador desconectado");
}

async fn send(socket: &mut WebSocket, message: &ServerMessage) -> Result<(), axum::Error> {
    let text = serde_json::to_string(message).expect("mensagem serializável");
    socket.send(Message::Text(text.into())).await
}

async fn handle_client(app: &App, text: &str) {
    match serde_json::from_str::<ClientMessage>(text) {
        Ok(ClientMessage::Toggle { device }) => {
            info!(
                device = device.name(),
                "interruptor acionado na planta baixa"
            );
            app.toggle(device, "planta baixa").await;
        }
        Ok(ClientMessage::Temperature { value }) => app.temperature(value, "sensor").await,
        Ok(ClientMessage::SetAcTarget { value }) => app.set_ac_target(value, "planta baixa").await,
        Err(error) => warn!("mensagem inválida do navegador: {error}: {text}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::state::HouseState;

    #[tokio::test]
    async fn invalid_client_message_is_ignored() {
        let app = App::new();
        handle_client(&app, "{not-json").await;
        assert_eq!(app.snapshot().await, HouseState::default());
    }

    #[tokio::test]
    async fn set_ac_target_message_updates_state() {
        let app = App::new();
        handle_client(&app, r#"{"type":"set_ac_target","value":24.5}"#).await;
        assert_eq!(app.snapshot().await.living_room_ac_target, 24.5);
    }

    #[tokio::test]
    async fn toggle_message_updates_state() {
        let app = App::new();
        handle_client(&app, r#"{"type":"toggle","device":"living_room_light"}"#).await;
        assert!(app.snapshot().await.living_room_light);
    }
}
