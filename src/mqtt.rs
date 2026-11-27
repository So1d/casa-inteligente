//! Cliente MQTT: assina os canais de comando, publica os canais de estado e
//! anuncia os dispositivos ao Home Assistant via MQTT Discovery.

use std::sync::Arc;
use std::time::Duration;

use rumqttc::{AsyncClient, Event, MqttOptions, Packet, Publish, QoS};
use serde_json::{Value, json};
use tracing::{info, warn};

use crate::app::{
    AC_TEMPERATURE_COMMAND_TOPIC, AC_TEMPERATURE_STATE_TOPIC, App, TEMPERATURE_TOPIC,
};
use crate::state::{
    Device, ac_mode_payload, parse_ac_mode, parse_command, parse_temperature, state_payload,
};

/// Canais de comando assinados explicitamente (nunca canais de /state).
const COMMAND_TOPICS: [&str; 4] = [
    "casa/sala/luz/set",
    "casa/quarto/luz/set",
    "casa/sala/ar/mode/set",
    AC_TEMPERATURE_COMMAND_TOPIC,
];
const HOME_ASSISTANT_STATUS: &str = "homeassistant/status";

/// Sobe o laço do cliente MQTT. O `rumqttc` reconecta sozinho: cada erro no
/// `poll` é seguido por uma nova tentativa, e cada `ConnAck` refaz as
/// assinaturas e republica o discovery.
pub async fn run(app: Arc<App>, host: String, port: u16) {
    let mut options = MqttOptions::new("casa-simulador", &host, port);
    options.set_keep_alive(Duration::from_secs(5));
    options.set_clean_session(true);

    let (client, mut eventloop) = AsyncClient::new(options, 128);
    app.set_client(client.clone()).await;

    loop {
        match eventloop.poll().await {
            Ok(Event::Incoming(Packet::ConnAck(_))) => {
                info!("conectado ao broker MQTT em {host}:{port}");

                for topic in COMMAND_TOPICS {
                    if let Err(error) = client.subscribe(topic, QoS::AtLeastOnce).await {
                        warn!("falha ao assinar {topic}: {error}");
                    }
                }
                if let Err(error) = client
                    .subscribe(HOME_ASSISTANT_STATUS, QoS::AtLeastOnce)
                    .await
                {
                    warn!("falha ao assinar {HOME_ASSISTANT_STATUS}: {error}");
                }

                publish_discovery(&client).await;
                publish_all_states(&app).await;
            }
            Ok(Event::Incoming(Packet::Publish(message))) => {
                handle_message(&app, &client, message).await;
            }
            Ok(_) => {}
            Err(error) => {
                warn!("MQTT desconectado ({error}); tentando de novo em 2 s");
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    }
}

async fn handle_message(app: &App, client: &AsyncClient, message: Publish) {
    // O Home Assistant avisa quando entra online; nesse momento repetimos o
    // discovery e os estados, cobrindo o caso de o HA reiniciar depois do
    // simulador.
    if message.topic == HOME_ASSISTANT_STATUS {
        if message.payload.as_ref() == b"online" {
            info!("Home Assistant ficou online, republicando discovery e estados");
            publish_discovery(client).await;
            publish_all_states(app).await;
        }
        return;
    }

    // Temperatura alvo do ar-condicionado (`float`, vírgula ou ponto
    // decimal, limitada e arredondada; payload inválido é ignorado).
    if message.topic == AC_TEMPERATURE_COMMAND_TOPIC {
        match parse_temperature(&message.payload) {
            Some(value) => {
                info!(
                    topic = %message.topic,
                    payload = %String::from_utf8_lossy(&message.payload),
                    "← comando MQTT"
                );
                app.set_ac_target(value, "home assistant").await;
            }
            None => warn!(
                topic = %message.topic,
                payload = %String::from_utf8_lossy(&message.payload),
                "payload inválido ignorado"
            ),
        }
        return;
    }

    let Some(device) = Device::from_command_topic(&message.topic) else {
        return;
    };

    // O ar-condicionado fala `off`/`cool`; as luzes falam `ON`/`OFF`.
    let parsed = match device {
        Device::LivingRoomAc => parse_ac_mode(&message.payload),
        _ => parse_command(&message.payload),
    };

    match parsed {
        Some(on) => {
            info!(
                topic = %message.topic,
                payload = %String::from_utf8_lossy(&message.payload),
                "← comando MQTT"
            );
            app.apply(device, on, "home assistant").await;
        }
        None => warn!(
            topic = %message.topic,
            payload = %String::from_utf8_lossy(&message.payload),
            "payload inválido ignorado"
        ),
    }
}

/// Publica os payloads de MQTT Discovery (retained) que fazem o Home
/// Assistant criar as entidades sozinho.
async fn publish_discovery(client: &AsyncClient) {
    let device = json!({
        "identifiers": ["casa_simulada"],
        "name": "Casa Simulada",
        "manufacturer": "UTFPR, Paradigmas de Linguagens",
        "model": "Simulador MQTT",
        "sw_version": env!("CARGO_PKG_VERSION"),
    });

    let living_room_light = json!({
        "name": "Luz da Sala",
        "unique_id": "casa_luz_sala",
        "default_entity_id": "light.luz_da_sala",
        "command_topic": Device::LivingRoomLight.command_topic(),
        "state_topic": Device::LivingRoomLight.state_topic(),
        "payload_on": "ON",
        "payload_off": "OFF",
        "device": device.clone(),
    });

    let bedroom_light = json!({
        "name": "Luz do Quarto",
        "unique_id": "casa_luz_quarto",
        "default_entity_id": "light.luz_do_quarto",
        "command_topic": Device::BedroomLight.command_topic(),
        "state_topic": Device::BedroomLight.state_topic(),
        "payload_on": "ON",
        "payload_off": "OFF",
        "device": device.clone(),
    });

    let living_room_ac = json!({
        "name": "Ar-Condicionado da Sala",
        "unique_id": "casa_ar_sala",
        "default_entity_id": "climate.ar_condicionado_sala",
        "modes": ["off", "cool"],
        "mode_command_topic": Device::LivingRoomAc.command_topic(),
        "mode_state_topic": Device::LivingRoomAc.state_topic(),
        "temperature_command_topic": AC_TEMPERATURE_COMMAND_TOPIC,
        "temperature_state_topic": AC_TEMPERATURE_STATE_TOPIC,
        "current_temperature_topic": TEMPERATURE_TOPIC,
        "min_temp": 18,
        "max_temp": 30,
        "temp_step": 0.5,
        "temperature_unit": "C",
        "device": device.clone(),
    });

    let temperature_sensor = json!({
        "name": "Temperatura da Sala",
        "unique_id": "casa_temperatura_sala",
        "default_entity_id": "sensor.temperatura_sala",
        "state_topic": TEMPERATURE_TOPIC,
        "unit_of_measurement": "°C",
        "device_class": "temperature",
        "state_class": "measurement",
        "device": device,
    });

    publish_json(
        client,
        "homeassistant/light/casa_luz_sala/config",
        &living_room_light,
    )
    .await;
    publish_json(
        client,
        "homeassistant/light/casa_luz_quarto/config",
        &bedroom_light,
    )
    .await;
    // Apaga a entidade antiga `switch` (payload vazio retained) antes de
    // anunciar o `climate` no mesmo unique_id.
    if let Err(error) = client
        .publish(
            "homeassistant/switch/casa_ar_sala/config",
            QoS::AtLeastOnce,
            true,
            Vec::new(),
        )
        .await
    {
        warn!("falha ao remover discovery antigo do ar-condicionado: {error}");
    }
    publish_json(
        client,
        "homeassistant/climate/casa_ar_sala/config",
        &living_room_ac,
    )
    .await;
    publish_json(
        client,
        "homeassistant/sensor/casa_temperatura_sala/config",
        &temperature_sensor,
    )
    .await;
}

async fn publish_json(client: &AsyncClient, topic: &str, value: &Value) {
    let payload = match serde_json::to_vec(value) {
        Ok(payload) => payload,
        Err(error) => {
            warn!("falha ao serializar discovery: {error}");
            return;
        }
    };

    if let Err(error) = client.publish(topic, QoS::AtLeastOnce, true, payload).await {
        warn!("falha ao publicar discovery em {topic}: {error}");
        return;
    }
    info!(topic, "discovery publicado");
}

/// Republica o estado atual de tudo. Os estados são retained, então isso
/// também serve para reconstruir o painel do HA depois de um restart.
async fn publish_all_states(app: &App) {
    let state = app.snapshot().await;

    for device in Device::ALL {
        // Luzes: ON/OFF; ar-condicionado: off/cool.
        let payload = match device {
            Device::LivingRoomAc => ac_mode_payload(state.get(device)),
            _ => state_payload(state.get(device)),
        };
        app.publish(device.state_topic(), payload).await;
    }

    // Temperatura alvo do ar-condicionado (retained, 1 casa decimal).
    app.publish(
        AC_TEMPERATURE_STATE_TOPIC,
        format!("{:.1}", state.living_room_ac_target),
    )
    .await;

    app.publish(
        TEMPERATURE_TOPIC,
        format!("{:.1}", state.living_room_temperature),
    )
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_client() -> (AsyncClient, rumqttc::EventLoop) {
        AsyncClient::new(MqttOptions::new("teste", "127.0.0.1", 1883), 128)
    }

    fn message(topic: &str, payload: &[u8]) -> Publish {
        Publish::new(topic, QoS::AtLeastOnce, payload.to_vec())
    }

    #[tokio::test]
    async fn invalid_light_payload_is_ignored() {
        let app = App::new();
        let (client, _eventloop) = test_client();
        handle_message(&app, &client, message("casa/sala/luz/set", b"talvez")).await;
        assert!(!app.snapshot().await.living_room_light);
    }

    #[tokio::test]
    async fn invalid_ac_target_payload_is_ignored() {
        let app = App::new();
        let (client, _eventloop) = test_client();
        handle_message(&app, &client, message(AC_TEMPERATURE_COMMAND_TOPIC, b"NaN")).await;
        assert_eq!(app.snapshot().await.living_room_ac_target, 24.0);
    }

    #[tokio::test]
    async fn ac_target_accepts_comma_and_clamps() {
        let app = App::new();
        let (client, _eventloop) = test_client();
        handle_message(
            &app,
            &client,
            message(AC_TEMPERATURE_COMMAND_TOPIC, b"24,5"),
        )
        .await;
        assert_eq!(app.snapshot().await.living_room_ac_target, 24.5);

        handle_message(&app, &client, message(AC_TEMPERATURE_COMMAND_TOPIC, b"99")).await;
        assert_eq!(app.snapshot().await.living_room_ac_target, 30.0);
    }

    #[tokio::test]
    async fn unknown_topic_is_ignored() {
        let app = App::new();
        let (client, _eventloop) = test_client();
        handle_message(&app, &client, message("casa/desconhecido/set", b"ON")).await;
        assert_eq!(app.snapshot().await, crate::state::HouseState::default());
    }
}
