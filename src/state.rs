//! Modelo de estado da casa simulada e a tradução entre tópicos MQTT e
//! dispositivos. Tudo aqui é síncrono e puro para poder ser testado sem
//! broker, sem rede e sem navegador.

use serde::{Deserialize, Serialize};

/// Faixa aceita pelo sensor de temperatura simulado.
const TEMP_MIN: f32 = 5.0;
const TEMP_MAX: f32 = 45.0;

/// Faixa e padrão de temperatura alvo do ar-condicionado.
pub const AC_TEMP_MIN: f32 = 18.0;
pub const AC_TEMP_MAX: f32 = 30.0;
pub const AC_TEMP_DEFAULT: f32 = 24.0;
/// Passo do setpoint do ar-condicionado.
pub const AC_TEMP_STEP: f32 = 0.5;

/// Dispositivos controláveis da casa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Device {
    LivingRoomLight,
    BedroomLight,
    LivingRoomAc,
}

impl Device {
    pub const ALL: [Device; 3] = [
        Device::LivingRoomLight,
        Device::BedroomLight,
        Device::LivingRoomAc,
    ];

    /// Nome legível, usado nos logs da apresentação.
    pub fn name(self) -> &'static str {
        match self {
            Device::LivingRoomLight => "Luz da Sala",
            Device::BedroomLight => "Luz do Quarto",
            Device::LivingRoomAc => "Ar-Condicionado da Sala",
        }
    }

    /// Canal de comando: é aqui que o Home Assistant publica.
    /// O simulador apenas assina este tópico.
    pub fn command_topic(self) -> &'static str {
        match self {
            Device::LivingRoomLight => "casa/sala/luz/set",
            Device::BedroomLight => "casa/quarto/luz/set",
            Device::LivingRoomAc => "casa/sala/ar/mode/set",
        }
    }

    /// Canal de confirmação de estado: é aqui que o simulador publica
    /// (retained). O simulador nunca assina este tópico.
    pub fn state_topic(self) -> &'static str {
        match self {
            Device::LivingRoomLight => "casa/sala/luz/state",
            Device::BedroomLight => "casa/quarto/luz/state",
            Device::LivingRoomAc => "casa/sala/ar/mode/state",
        }
    }

    /// Descobre o dispositivo a partir de um tópico de comando recebido.
    pub fn from_command_topic(topic: &str) -> Option<Device> {
        Self::ALL
            .into_iter()
            .find(|device| device.command_topic() == topic)
    }
}

/// Interpreta o payload de um comando (`ON`/`OFF`, `1`/`0`, `true`/`false`).
pub fn parse_command(payload: &[u8]) -> Option<bool> {
    let text = std::str::from_utf8(payload).ok()?.trim();
    match text.to_ascii_uppercase().as_str() {
        "ON" | "1" | "TRUE" | "LIGAR" => Some(true),
        "OFF" | "0" | "FALSE" | "DESLIGAR" => Some(false),
        _ => None,
    }
}

/// Formata o estado de um dispositivo como o payload MQTT esperado.
pub fn state_payload(on: bool) -> &'static str {
    if on { "ON" } else { "OFF" }
}

/// Interpreta o modo do ar-condicionado (`off`/`cool` e equivalentes).
///
/// Aceita `off`, `cool`, `OFF`, `COOL`, `ON`→cool, `OFF`→off, `1`→cool,
/// `0`→off, `true`→cool, `false`→off (sem diferença de maiúsculas).
pub fn parse_ac_mode(payload: &[u8]) -> Option<bool> {
    let text = std::str::from_utf8(payload).ok()?.trim();
    match text.to_ascii_uppercase().as_str() {
        "COOL" | "ON" | "1" | "TRUE" => Some(true),
        "OFF" | "0" | "FALSE" => Some(false),
        _ => None,
    }
}

/// Formata o modo do ar-condicionado para o climate do Home Assistant.
pub fn ac_mode_payload(on: bool) -> &'static str {
    if on { "cool" } else { "off" }
}

/// Normaliza uma temperatura alvo: ignora valores não finitos, limita a
/// [`AC_TEMP_MIN`]..=[`AC_TEMP_MAX`] e arredonda ao passo de 0.5 °C
/// (resultado com no máximo 1 casa decimal).
pub fn clamp_ac_target(value: f32) -> Option<f32> {
    if !value.is_finite() {
        return None;
    }
    let clamped = value.clamp(AC_TEMP_MIN, AC_TEMP_MAX);
    let steps = (clamped / AC_TEMP_STEP).round();
    Some(steps * AC_TEMP_STEP)
}

/// Interpreta uma temperatura alvo em UTF-8. Aceita vírgula ou ponto como
/// separador decimal (`24`, `24.5`, `24,5`), limita a 18..30 e arredonda ao
/// passo de 0.5 °C. Payloads inválidos ou não finitos devolvem `None`.
pub fn parse_temperature(payload: &[u8]) -> Option<f32> {
    let text = std::str::from_utf8(payload).ok()?.trim();
    let normalized = text.replace(',', ".");
    let value: f32 = normalized.parse().ok()?;
    clamp_ac_target(value)
}

/// Estado oficial da casa, mantido em memória pelo simulador.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HouseState {
    pub living_room_light: bool,
    pub bedroom_light: bool,
    pub living_room_ac: bool,
    pub living_room_temperature: f32,
    /// Temperatura alvo do ar-condicionado (modo cool manual).
    pub living_room_ac_target: f32,
    pub ac_target_temperature: f32,
}

impl Default for HouseState {
    fn default() -> Self {
        Self {
            living_room_light: false,
            bedroom_light: false,
            living_room_ac: false,
            living_room_temperature: 25.0,
            living_room_ac_target: AC_TEMP_DEFAULT,
            ac_target_temperature: AC_TEMP_DEFAULT,
        }
    }
}

impl HouseState {
    pub fn get(&self, device: Device) -> bool {
        match device {
            Device::LivingRoomLight => self.living_room_light,
            Device::BedroomLight => self.bedroom_light,
            Device::LivingRoomAc => self.living_room_ac,
        }
    }

    /// Aplica um comando. Devolve `true` se o estado realmente mudou, para
    /// que quem chama publique apenas transições (e não ecos).
    pub fn set(&mut self, device: Device, on: bool) -> bool {
        let field = match device {
            Device::LivingRoomLight => &mut self.living_room_light,
            Device::BedroomLight => &mut self.bedroom_light,
            Device::LivingRoomAc => &mut self.living_room_ac,
        };
        if *field == on {
            return false;
        }
        *field = on;
        true
    }

    /// Atualiza a leitura do sensor, limitada a uma faixa plausível.
    /// Devolve `true` se a leitura mudou.
    pub fn set_temperature(&mut self, value: f32) -> bool {
        if !value.is_finite() {
            return false;
        }
        let value = value.clamp(TEMP_MIN, TEMP_MAX);
        let rounded = (value * 10.0).round() / 10.0;
        if (self.living_room_temperature - rounded).abs() < f32::EPSILON {
            return false;
        }
        self.living_room_temperature = rounded;
        true
    }

    /// Atualiza a temperatura alvo do ar-condicionado (faixa 18..30, passo de
    /// 0.5 °C). Valores não finitos são ignorados; nunca desliga o
    /// ar-condicionado. Devolve `true` se o alvo realmente mudou.
    pub fn set_ac_target_temperature(&mut self, value: f32) -> bool {
        let Some(target) = clamp_ac_target(value) else {
            return false;
        };
        if (self.living_room_ac_target - target).abs() < f32::EPSILON {
            return false;
        }
        self.living_room_ac_target = target;
        self.ac_target_temperature = target;
        true
    }
}

/// Mensagens que o servidor envia ao navegador via WebSocket.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    State { state: HouseState, origin: String },
}

/// Mensagens que o navegador envia ao servidor.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    Toggle { device: Device },
    Temperature { value: f32 },
    SetAcTarget { value: f32 },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_command_topics() {
        assert_eq!(
            Device::from_command_topic("casa/sala/luz/set"),
            Some(Device::LivingRoomLight)
        );
        assert_eq!(
            Device::from_command_topic("casa/quarto/luz/set"),
            Some(Device::BedroomLight)
        );
        assert_eq!(
            Device::from_command_topic("casa/sala/ar/mode/set"),
            Some(Device::LivingRoomAc)
        );
    }

    #[test]
    fn ignores_state_and_unknown_topics() {
        assert_eq!(Device::from_command_topic("casa/sala/luz/state"), None);
        assert_eq!(Device::from_command_topic("casa/varanda/luz/set"), None);
        assert_eq!(Device::from_command_topic(""), None);
    }

    #[test]
    fn parses_accepted_payloads() {
        assert_eq!(parse_command(b"ON"), Some(true));
        assert_eq!(parse_command(b"off"), Some(false));
        assert_eq!(parse_command(b" 1 \n"), Some(true));
        assert_eq!(parse_command(b"0"), Some(false));
        assert_eq!(parse_command(b"true"), Some(true));
        assert_eq!(parse_command(b"FALSE"), Some(false));
        assert_eq!(parse_command(b"ligar"), Some(true));
        assert_eq!(parse_command(b"desligar"), Some(false));
    }

    #[test]
    fn rejects_invalid_payloads() {
        assert_eq!(parse_command(b"talvez"), None);
        assert_eq!(parse_command(b""), None);
        assert_eq!(parse_command(&[0xff, 0xfe]), None);
    }

    #[test]
    fn repeated_command_is_not_a_change() {
        let mut state = HouseState::default();
        assert!(state.set(Device::LivingRoomLight, true));
        assert!(!state.set(Device::LivingRoomLight, true));
        assert!(state.set(Device::LivingRoomLight, false));
        assert!(!state.set(Device::LivingRoomLight, false));
    }

    #[test]
    fn devices_are_independent() {
        let mut state = HouseState::default();
        state.set(Device::LivingRoomLight, true);
        assert!(state.get(Device::LivingRoomLight));
        assert!(!state.get(Device::BedroomLight));
        assert!(!state.get(Device::LivingRoomAc));
    }

    #[test]
    fn temperature_is_clamped_and_rounded() {
        let mut state = HouseState::default();
        assert!(state.set_temperature(26.47));
        assert_eq!(state.living_room_temperature, 26.5);
        assert!(state.set_temperature(-40.0));
        assert_eq!(state.living_room_temperature, TEMP_MIN);
        assert!(state.set_temperature(200.0));
        assert_eq!(state.living_room_temperature, TEMP_MAX);
    }

    #[test]
    fn invalid_temperature_is_ignored() {
        let mut state = HouseState::default();
        assert!(!state.set_temperature(f32::NAN));
        assert!(!state.set_temperature(f32::INFINITY));
        assert_eq!(state.living_room_temperature, 25.0);
    }

    #[test]
    fn ac_mode_payload_is_off_or_cool() {
        assert_eq!(ac_mode_payload(true), "cool");
        assert_eq!(ac_mode_payload(false), "off");
    }

    #[test]
    fn parses_ac_mode_payloads() {
        assert_eq!(parse_ac_mode(b"cool"), Some(true));
        assert_eq!(parse_ac_mode(b"COOL\n"), Some(true));
        assert_eq!(parse_ac_mode(b"off"), Some(false));
        assert_eq!(parse_ac_mode(b"OFF"), Some(false));
        assert_eq!(parse_ac_mode(b"ON"), Some(true));
        assert_eq!(parse_ac_mode(b"1"), Some(true));
        assert_eq!(parse_ac_mode(b"0"), Some(false));
        assert_eq!(parse_ac_mode(b"true"), Some(true));
        assert_eq!(parse_ac_mode(b"false"), Some(false));
        assert_eq!(parse_ac_mode(b"heat"), None);
        assert_eq!(parse_ac_mode(b"talvez"), None);
        assert_eq!(parse_ac_mode(b""), None);
    }

    #[test]
    fn parses_and_clamps_ac_target_temperature() {
        assert_eq!(parse_temperature(b"24"), Some(24.0));
        assert_eq!(parse_temperature(b"24.5"), Some(24.5));
        assert_eq!(parse_temperature(b"24,5"), Some(24.5));
        assert_eq!(parse_temperature(b"23.4"), Some(23.5));
        assert_eq!(parse_temperature(b" 24.0 "), Some(24.0));
        assert_eq!(parse_temperature(b" 10.0 "), Some(AC_TEMP_MIN));
        assert_eq!(parse_temperature(b"17"), Some(AC_TEMP_MIN));
        assert_eq!(parse_temperature(b"40.0"), Some(AC_TEMP_MAX));
        assert_eq!(parse_temperature(b"31"), Some(AC_TEMP_MAX));
        assert_eq!(parse_temperature(b"NaN"), None);
        assert_eq!(parse_temperature(b"abc"), None);
        assert_eq!(parse_temperature(b""), None);
    }

    #[test]
    fn clamps_ac_target_setpoint() {
        assert_eq!(clamp_ac_target(24.0), Some(24.0));
        assert_eq!(clamp_ac_target(24.5), Some(24.5));
        assert_eq!(clamp_ac_target(24.25), Some(24.5));
        assert_eq!(clamp_ac_target(17.9), Some(AC_TEMP_MIN));
        assert_eq!(clamp_ac_target(30.1), Some(AC_TEMP_MAX));
        assert_eq!(clamp_ac_target(1000.0), Some(AC_TEMP_MAX));
        assert_eq!(clamp_ac_target(-1000.0), Some(AC_TEMP_MIN));
    }

    #[test]
    fn ac_target_setpoint_rejects_non_finite_values() {
        assert_eq!(clamp_ac_target(f32::NAN), None);
        assert_eq!(clamp_ac_target(f32::INFINITY), None);
        assert_eq!(clamp_ac_target(f32::NEG_INFINITY), None);
        assert_eq!(parse_temperature(b"NaN"), None);
        assert_eq!(parse_temperature(b"inf"), None);
        assert_eq!(parse_temperature(b"-inf"), None);

        let mut state = HouseState::default();
        assert!(!state.set_ac_target_temperature(f32::NAN));
        assert!(!state.set_ac_target_temperature(f32::INFINITY));
        assert!(!state.set_ac_target_temperature(f32::NEG_INFINITY));
        assert_eq!(state.living_room_ac_target, AC_TEMP_DEFAULT);
    }

    #[test]
    fn ac_target_temperature_updates_and_ignores_noops() {
        let mut state = HouseState::default();
        assert!(!state.set_ac_target_temperature(24.0));
        assert!(state.set_ac_target_temperature(22.3));
        assert_eq!(state.living_room_ac_target, 22.5);
        assert_eq!(state.ac_target_temperature, 22.5);
        assert!(!state.set_ac_target_temperature(22.5));
        assert!(!state.set_ac_target_temperature(f32::NAN));
        // Mudar o alvo nunca mexe no modo do ar-condicionado.
        assert!(!state.living_room_ac);
    }

    #[test]
    fn ac_target_setpoint_is_clamped_to_range() {
        let mut state = HouseState::default();
        assert!(state.set_ac_target_temperature(10.0));
        assert_eq!(state.living_room_ac_target, AC_TEMP_MIN);
        assert!(state.set_ac_target_temperature(99.0));
        assert_eq!(state.living_room_ac_target, AC_TEMP_MAX);
    }

    #[test]
    fn house_state_serializes_with_living_room_ac_target() {
        let state = HouseState::default();
        let json = serde_json::to_value(&state).expect("estado serializável");
        assert_eq!(json["living_room_ac_target"], 24.0);
        assert_eq!(json["living_room_ac"], false);
        // snake_case em todos os campos.
        for key in json.as_object().expect("objeto").keys() {
            assert!(key.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'));
        }
    }

    #[test]
    fn client_message_set_ac_target_deserializes() {
        let message: ClientMessage =
            serde_json::from_str(r#"{"type":"set_ac_target","value":24.5}"#)
                .expect("mensagem válida");
        match message {
            ClientMessage::SetAcTarget { value } => assert_eq!(value, 24.5),
            other => panic!("mensagem inesperada: {other:?}"),
        }
    }
}
