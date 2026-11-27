# Arquitetura, Casa Inteligente

Simulador offline de automação residencial. Um único binário Rust é controlador, ponte MQTT e servidor HTTP/WebSocket; a interface é uma planta baixa em HTML/SVG servida direto por ele; Mosquitto é o broker local; Home Assistant é opcional e recebe tudo via MQTT Discovery. Sem cloud, sem Node, sem CDN.

## Componentes

### Binário Rust (`casa-inteligente`, edição 2024)

- `src/main.rs`: inicializa `tracing` (`EnvFilter`, `RUST_LOG`, padrão `info`, formato compacto sem target), lê env `MQTT_HOST` (padrão `127.0.0.1`), `MQTT_PORT` (padrão `1883`) e `HTTP_ADDR` (padrão `0.0.0.0:3030`), cria `App`, faz `tokio::spawn(mqtt::run(...))`, abre `TcpListener`, serve `axum::serve(web::router(app))`. Falha ao abrir a porta HTTP faz `panic`; falha MQTT não derruba o servidor.
- `src/app.rs` (`App`): estado compartilhado `Arc<App>`. `state: RwLock<HouseState>`, `client: RwLock<Option<AsyncClient>>` (cliente rumqttc injetado pelo laço MQTT) e `events: broadcast::Sender<ServerMessage>` (capacidade 64). Toda mudança passa por aqui: atualiza memória, publica confirmação no MQTT retained e avisa os navegadores. `apply(device, on, origin)`, `set_ac_target(value, origin)`, `temperature(value, origin)`, `publish(topic, payload)`, `snapshot()`, `subscribe()`.
- `src/mqtt.rs`: cliente rumqttc `AsyncClient`. `COMMAND_TOPICS` assinados com QoS `AtLeastOnce`; nunca assina tópicos `/state`. Reconexão automática: cada erro no `eventloop.poll()` é seguido de `sleep(2s)` e nova tentativa; em cada `ConnAck` refaz assinaturas, republica discovery e republica todos os estados. Payloads inválidos são ignorados com `warn`. MQTT Discovery retained para o Home Assistant.
- `src/state.rs`: modelo puro e síncrono, testável sem broker/rede/navegador. `HouseState`, `Device`, tradução tópico MQTT <-> dispositivo, `parse_command`, `parse_ac_mode`, `parse_temperature`, `clamp_ac_target`, `state_payload`, `ac_mode_payload`, `ServerMessage`, `ClientMessage`, testes unitários.
- `src/web.rs`: servidor HTTP + WebSocket. Rotas `GET /`, `GET /app.js`, `GET /style.css`, `GET /ws`. Serve `static/` do disco a cada requisição com fallback `include_str!`. Sem autenticação.

### Frontend (`static/`, sem build)

- `static/index.html`: página `lang="pt-BR"`, `<svg viewBox="0 0 1000 620">`, comodos SALA (x 40..600) e QUARTO (x 600..960), dispositivos `data-device`, painel `.sensor-panel` `SENSOR SALA`, painel `.ac-panel` `ALVO`, botões `+`/`-`, `<script src="/app.js">`.
- `static/app.js`: WebSocket `ws://<host>/ws`, reconexão com backoff (500 ms * 2^n, teto 5000 ms), `render()`, contratos `toggle`/`temperature`/`set_ac_target`, `stopPropagation`, física da temperatura simulada no navegador. Não conhece MQTT nem Home Assistant.
- `static/style.css`: paleta escura para projetor, estilos SVG, `.on`, `.device`, `.sensor-panel`, `.ac-panel`, `.ac-step`, estados `.cold`/`.warm`/`.hot`. Sem recompilar ao editar.

### Infra local (docker compose, não editar)

- `mosquitto` (`eclipse-mosquitto:latest`, container `casa-mosquitto`, porta `1883:1883`, `mosquitto/mosquitto.conf` ro, volume `:Z`). Acesso anônimo de propósito: demo local sem credenciais. `restart: unless-stopped`.
- `homeassistant` (`ghcr.io/home-assistant/home-assistant:stable`, container `casa-homeassistant`, porta `8123:8123`, volume `./homeassistant:/config:Z`, `TZ=America/Sao_Paulo`, `depends_on: mosquitto`, `restart: unless-stopped`). Config versionada em `homeassistant/`; artefatos de runtime em `homeassistant/.storage/` (gitignored, não commitar).
- Portas: `3030` HTTP + WebSocket Rust; `1883` MQTT; `8123` Home Assistant.

## Offline

Tudo roda na máquina local. Sem cloud, sem serviços externos, sem CDN, sem Node no navegador. Broker MQTT local anônimo (`mosquitto` no compose ou host apontado por `MQTT_HOST`). Frontend servido pelo próprio binário; arquivos `static/` lidos do disco ao vivo; fallback embutido no binário com `include_str!("../static/...")` se o arquivo faltar no disco. Se o broker cair, o Rust continua servindo a planta baixa e reconecta ao broker sozinho; publicações feitas sem cliente MQTT conectado são perdidas com aviso no log. Estado é só em memória; estados MQTT retained e republicação em `ConnAck`/`homeassistant/status=online` reconstroem consumidores após restart.

## Fluxo de dados

Duas portas de entrada convergem no mesmo `App`, que serializa mudanças com `RwLock`, publica MQTT retained e faz `broadcast` WebSocket. Nenhuma mudança de estado acontece direto no frontend sem passar pelo Rust, e nada vai direto do navegador ao MQTT.

### Caminho WebSocket (planta baixa)

1. Navegador conecta em `ws://<host>/ws`.
2. Servidor envia snapshot inicial `{"type":"state","state":<HouseState>,"origin":"conexao"}` (F5 ou aba nova mostra estado real, não tela vazia).
3. Navegador envia JSON `{"type":"toggle","device":<snake_case>}`, `{"type":"temperature","value":n}` ou `{"type":"set_ac_target","value":n}`.
   - `toggle`: servidor lê `snapshot().get(device)`, aplica `!current`, `origin="planta baixa"`.
   - `temperature`: sensor simulado do navegador, `origin="sensor"`.
   - `set_ac_target`: setpoint do ar, `origin="planta baixa"`.
   - JSON inválido ou `type` desconhecido: `warn`, ignorado.
4. `App` aplica, publica no MQTT e faz `broadcast`; todos os navegadores conectados recebem `{"type":"state","state":...,"origin":...}`.
5. A física da temperatura roda no navegador (`setInterval` 2000 ms); cada leitura nova vira `{"type":"temperature","value":n}`; o servidor republica em `casa/sala/temperatura/state`.
6. Se o navegador atrasar (`RecvError::Lagged`), servidor reenvia snapshot com `origin="ressincronizacao"`. Canal fechado encerra o socket.

### Caminho MQTT (Home Assistant e ferramentas)

Entrada assinada (QoS `AtLeastOnce`, nunca canais `/state`):

- `casa/sala/luz/set`: comando da Luz da Sala (`light.luz_da_sala`).
- `casa/quarto/luz/set`: comando da Luz do Quarto (`light.luz_do_quarto`).
- `casa/sala/ar/mode/set`: modo do ar-condicionado (`climate.ar_condicionado_sala`), `off`/`cool`.
- `casa/sala/ar/temperature/set`: setpoint do ar, float 18..30 passo 0.5 (aceita vírgula ou ponto, `24`, `24.5`, `24,5`; clampa e arredonda; payload inválido ignorado; nunca desliga o ar).
- `homeassistant/status`: se payload `online`, republica discovery e todos os estados.

Saída retained QoS `AtLeastOnce`:

- `casa/sala/luz/state`: `ON`/`OFF`.
- `casa/quarto/luz/state`: `ON`/`OFF`.
- `casa/sala/ar/mode/state`: `off`/`cool`.
- `casa/sala/ar/temperature/state`: setpoint `format!("{:.1}")`, 1 casa decimal.
- `casa/sala/temperatura/state`: temperatura da sala `format!("{:.1}")`; o simulador publica, o HA assina; `current_temperature_topic` do climate aponta para cá.
- `homeassistant/.../config`: discovery retained (ver abaixo).

A mesma mudança gera MQTT retained + `broadcast` WebSocket; `origin` identifica quem causou (`"planta baixa"`, `"home assistant"`, `"sensor"`, `"conexao"`, `"ressincronizacao"`). Só transições reais publicam: comando repetido (`HouseState::set` devolve `false`), alvo repetido ou inválido, leitura de temperatura igual ou não finita são ignorados, evitando ecos.

### Payloads aceitos

- Luzes: `ON`, `OFF`, `1`, `0`, `true`, `false`, `LIGAR`, `DESLIGAR` (case-insensitive, trim). Inválido: `None`, ignorado.
- Ar: `COOL`/`cool` -> ligado, `OFF`/`off` -> desligado; equivalentes `ON`->cool, `OFF`->off, `1`, `0`, `true`, `false` (case-insensitive, trim); `heat`, vazio, lixo: `None`. Estado publicado só `off`/`cool`.
- `parse_temperature` (MQTT e alvo): UTF-8, trim, vírgula ou ponto decimal; `NaN`/`inf`/não finito rejeitado; clamp `AC_TEMP_MIN=18.0`..`AC_TEMP_MAX=30.0`; arredonda ao passo `AC_TEMP_STEP=0.5`.
- Sensor simulado `set_temperature`: não finito ignorado; clamp `TEMP_MIN=5.0`..`TEMP_MAX=45.0`; arredonda 1 casa decimal; só publica se mudou.

## Estado

`HouseState` (serde `Serialize`, campos snake_case, `PartialEq`), mantido em memória, sem persistência em disco:

- `living_room_light: bool` (padrão `false`): Luz da Sala.
- `bedroom_light: bool` (padrão `false`): Luz do Quarto.
- `living_room_ac: bool` (padrão `false`): ar-condicionado ligado (`cool`).
- `living_room_temperature: f32` (padrão `25.0`): temperatura atual da sala, sensor simulado no navegador, faixa plausível 5..45, 1 casa decimal.
- `living_room_ac_target: f32` (padrão `AC_TEMP_DEFAULT=24.0`): temperatura alvo do ar, 18..30 passo 0.5.
- `ac_target_temperature: f32` (padrão `24.0`): alias espelhando `living_room_ac_target`; mantido sincronizado por `set_ac_target_temperature`. Contrato frontend usa `living_room_ac_target`; não invente campos.

`Device` (serde snake_case): `living_room_light`, `bedroom_light`, `living_room_ac`; `Device::ALL`; `command_topic()`, `state_topic()`, `from_command_topic()`, `name()`. `set(device, on)` só publica transição. Mudar o alvo nunca liga/desliga o ar nem publica modo. `ServerMessage::State` `{"type":"state","state":...,"origin":...}`; `ClientMessage` `{"type":"toggle"...}`, `{"type":"temperature"...}`, `{"type":"set_ac_target"...}`.

## MQTT Discovery

`publish_discovery` publica retained QoS `AtLeastOnce` em cada `ConnAck` e ao receber `homeassistant/status=online`. Dispositivo único: `identifiers: ["casa_simulada"]`, `name: "Casa Simulada"`, `manufacturer: "UTFPR, Paradigmas de Linguagens"`, `model: "Simulador MQTT"`, `sw_version: env!("CARGO_PKG_VERSION")`. Depois `publish_all_states` republica tudo (luzes, modo do ar, alvo, temperatura).

Entidades no Home Assistant (container `casa-homeassistant`, integração MQTT manual: broker `mosquitto`, porta `1883`, usuário/senha em branco; depois aparecem em **Dispositivos > Casa Simulada**):

- `homeassistant/light/casa_luz_sala/config`: `light.luz_da_sala`, `unique_id casa_luz_sala`, `command_topic casa/sala/luz/set`, `state_topic casa/sala/luz/state`, `payload_on ON`, `payload_off OFF`.
- `homeassistant/light/casa_luz_quarto/config`: `light.luz_do_quarto`, `unique_id casa_luz_quarto`, `command_topic casa/quarto/luz/set`, `state_topic casa/quarto/luz/state`, `payload_on ON`, `payload_off OFF`.
- `homeassistant/climate/casa_ar_sala/config`: `climate.ar_condicionado_sala`, `unique_id casa_ar_sala`, `modes ["off","cool"]`, `mode_command_topic casa/sala/ar/mode/set`, `mode_state_topic casa/sala/ar/mode/state`, `temperature_command_topic casa/sala/ar/temperature/set`, `temperature_state_topic casa/sala/ar/temperature/state`, `current_temperature_topic casa/sala/temperatura/state`, `min_temp 18`, `max_temp 30`, `temp_step 0.5`, `temperature_unit C`.
- `homeassistant/sensor/casa_temperatura_sala/config`: `sensor.temperatura_sala`, `unique_id casa_temperatura_sala`, `state_topic casa/sala/temperatura/state`, `unit_of_measurement °C`, `device_class temperature`, `state_class measurement`.
- Limpeza legada: publica payload vazio retained em `homeassistant/switch/casa_ar_sala/config` para remover a antiga entidade `switch` antes de anunciar o `climate` no mesmo `unique_id`.

No Home Assistant há também o helper `input_boolean.termostato_automatico` e a automação `ligar_ar_quando_quente` (só liga o ar quando a sala passa de 28 °C e o ar está `off`, setpoint 24 °C; **não há automação de desligar**; ver `homeassistant/`, não editado aqui). O ar é `climate.ar_condicionado_sala`, não `switch.ar_condicionado_sala`. Anti-gelar: setpoint mínimo 18 e ar para ao atingir o setpoint; nada força resfriamento abaixo disso.

## Decisões de design

- **Rust como ponte, não como fonte física**: a física da temperatura vive no navegador (`app.js`); o Rust só guarda o estado, valida, serializa, publica MQTT retained e sincroniza WS. Frontend não conhece MQTT/HA.
- **Estado único e puro**: `state.rs` síncrono sem rede para testes; `App` adiciona locks, MQTT e broadcast; transições só publicadas; comandos inválidos/repetidos ignorados.
- **Sem persistência**: memória + MQTT retained + republicação em reconexão e `homeassistant/status=online`; sem `.storage` do simulador; `.storage` do HA é gerado e não commitado.
- **Servidor estático ao vivo**: lê `static/` do disco a cada requisição; `include_str!` fallback; editar e F5 sem `cargo build`; sem Node/CDN.
- **MQTT simples local**: QoS `AtLeastOnce`, retained em estados e discovery, `clean_session`, keep-alive 5 s, reconnect 2 s, client id `casa-simulador`, anônimo; nunca assina `/state`.
- **Discovery**: entidades `casa_simulada`; `climate` em vez de `switch` para o ar; limpeza retained do discovery antigo; temperatura separada do setpoint.
- **Setpoint**: 18..30 °C passo 0.5, clamp + arredonda, valor inválido ignorado, nunca desliga o ar; o modo `off`/`cool` é independente.
- **Frontend preservado**: ids, classes, `data-device`, contratos WS e nomes de eventos estáveis; painéis só movem por `transform="translate(x y)"` com coordenadas locais.
- **Observabilidade**: `tracing`, `RUST_LOG`, logs `→ MQTT`, `← comando MQTT`, `origin`, `warn` em payload inválido/falha; sem dependências além de axum, rumqttc, tokio, serde, serde_json, tracing, tracing-subscriber.

## Ver também

- [Frontend](frontend.md)
- [Desenvolvimento](desenvolvimento.md)
- [Índice](README.md)
