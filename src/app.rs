//! Estado compartilhado entre o laço MQTT, o servidor HTTP/WebSocket e o
//! navegador. Toda mudança passa por aqui: atualiza a memória, publica a
//! confirmação no MQTT e avisa os navegadores conectados.

use std::sync::Arc;

use rumqttc::{AsyncClient, QoS};
use tokio::sync::{RwLock, broadcast};
use tracing::{info, warn};

use crate::state::{Device, HouseState, ServerMessage, ac_mode_payload, state_payload};

/// Tópico da leitura de temperatura (o simulador publica, o HA assina).
pub const TEMPERATURE_TOPIC: &str = "casa/sala/temperatura/state";
/// Tópicos da temperatura alvo do ar-condicionado.
pub const AC_TEMPERATURE_COMMAND_TOPIC: &str = "casa/sala/ar/temperature/set";
pub const AC_TEMPERATURE_STATE_TOPIC: &str = "casa/sala/ar/temperature/state";

pub struct App {
    state: RwLock<HouseState>,
    client: RwLock<Option<AsyncClient>>,
    events: broadcast::Sender<ServerMessage>,
}

impl App {
    pub fn new() -> Arc<Self> {
        let (events, _) = broadcast::channel(64);
        Arc::new(Self {
            state: RwLock::new(HouseState::default()),
            client: RwLock::new(None),
            events,
        })
    }

    pub async fn set_client(&self, client: AsyncClient) {
        *self.client.write().await = Some(client);
    }

    /// Encerra o cliente MQTT no shutdown e impede novas publicações.
    pub async fn disconnect_mqtt(&self) {
        let client = self.client.write().await.take();
        if let Some(client) = client
            && let Err(error) = client.disconnect().await
        {
            warn!("falha ao desconectar MQTT no shutdown: {error}");
        }
    }

    pub async fn snapshot(&self) -> HouseState {
        self.state.read().await.clone()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<ServerMessage> {
        self.events.subscribe()
    }

    /// Aplica um comando vindo do Home Assistant ou de um clique na planta
    /// baixa. Se o estado mudou, publica a confirmação no MQTT e avisa o
    /// navegador.
    pub async fn apply(&self, device: Device, on: bool, origin: &str) {
        let state = {
            let mut current = self.state.write().await;
            if !current.set(device, on) {
                info!(
                    device = device.name(),
                    value = on,
                    origin,
                    "comando ignorado (estado já era este)"
                );
                return;
            }
            current.clone()
        };

        self.commit_device_change(device, on, origin, state).await;
    }

    /// Inverte o estado atual de forma atômica, sem check-then-act fora do lock.
    pub async fn toggle(&self, device: Device, origin: &str) {
        let (on, state) = {
            let mut current = self.state.write().await;
            let on = !current.get(device);
            if !current.set(device, on) {
                return;
            }
            (on, current.clone())
        };

        self.commit_device_change(device, on, origin, state).await;
    }

    async fn commit_device_change(
        &self,
        device: Device,
        on: bool,
        origin: &str,
        state: HouseState,
    ) {
        info!(
            device = device.name(),
            value = on,
            origin,
            "estado atualizado"
        );

        let payload = match device {
            Device::LivingRoomAc => ac_mode_payload(on),
            _ => state_payload(on),
        };
        self.publish(device.state_topic(), payload).await;
        self.broadcast(state, origin);
    }

    /// Atualiza a temperatura alvo do ar-condicionado e publica no MQTT.
    /// Valores inválidos ou repetidos são ignorados; nunca desliga o
    /// ar-condicionado.
    pub async fn set_ac_target(&self, value: f32, origin: &str) {
        let state = {
            let mut current = self.state.write().await;
            if !current.set_ac_target_temperature(value) {
                return;
            }
            current.clone()
        };

        info!(
            target = state.living_room_ac_target,
            origin, "temperatura alvo do ar atualizada"
        );

        self.publish(
            AC_TEMPERATURE_STATE_TOPIC,
            format!("{:.1}", state.living_room_ac_target),
        )
        .await;
        self.broadcast(state, origin);
    }

    /// Recebe uma leitura do sensor simulado (que vive no navegador),
    /// guarda e repassa ao MQTT.
    pub async fn temperature(&self, value: f32, origin: &str) {
        let state = {
            let mut current = self.state.write().await;
            if !current.set_temperature(value) {
                return;
            }
            current.clone()
        };

        self.publish(
            TEMPERATURE_TOPIC,
            format!("{:.1}", state.living_room_temperature),
        )
        .await;
        self.broadcast(state, origin);
    }

    /// Publica um estado (retained) no broker. Sem cliente MQTT ainda, apenas
    /// registra no log.
    pub async fn publish(&self, topic: &str, payload: impl Into<String>) {
        let payload = payload.into();
        let client = self.client.read().await.clone();
        match client {
            Some(client) => {
                if let Err(error) = client
                    .publish(topic, QoS::AtLeastOnce, true, payload.as_bytes().to_vec())
                    .await
                {
                    warn!(topic, payload, "falha ao publicar no MQTT: {error}");
                    return;
                }
                info!(topic, payload, "→ MQTT");
            }
            None => warn!(
                topic,
                payload, "MQTT ainda não conectado; publicação perdida"
            ),
        }
    }

    fn broadcast(&self, state: HouseState, origin: &str) {
        let message = ServerMessage::State {
            state,
            origin: origin.to_owned(),
        };
        // Sem assinantes o envio falha silenciosamente, o que é esperado.
        let _ = self.events.send(message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn concurrent_toggles_are_atomic() {
        let app = App::new();
        let first = Arc::clone(&app);
        let second = Arc::clone(&app);

        tokio::join!(
            first.toggle(Device::LivingRoomLight, "teste-a"),
            second.toggle(Device::LivingRoomLight, "teste-b")
        );

        assert!(!app.snapshot().await.living_room_light);
    }
}
