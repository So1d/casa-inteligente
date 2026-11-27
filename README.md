# Casa Inteligente (Simulador MQTT)

Simulador **100% offline** de automação residencial para a disciplina **PLP 08 (Paradigmas de Linguagens)**, projeto "Casa Inteligente". Nada sai da máquina: sem nuvem, sem CDN, sem contas externas.

Stack: **Rust** (controlador e ponte MQTT/WebSocket, servidor HTTP embutido com **Axum** + **Tokio**), **Mosquitto** (broker MQTT), **Home Assistant** (regras e painel) e uma **planta baixa em HTML/SVG** (`static/`) servida direto pelo binário. Sem Node no frontend, sem rebuild para editar a interface.

Documentação detalhada em `docs/` (ver [Documentação](#documentação)).

---

## Visão geral

- Planta baixa interativa no navegador: clique (ou Enter/Espaço) nos dispositivos para acionar luzes e ar-condicionado; painel `ALVO` com botões **+/−** em passos de 0.5 °C ajusta o setpoint do ar; sensor de temperatura da sala simulado no próprio navegador.
- O Rust mantém o estado oficial da casa em memória, aplica comandos vindos do **navegador** (WebSocket) e do **Home Assistant** (MQTT), publica confirmações de estado **retained** no MQTT e devolve o estado a todos os navegadores conectados.
- Entidades criadas automaticamente no Home Assistant via **MQTT Discovery**; automação de termostato ativável já versionada.
- Projeto pedagógico: código em inglês, comentários em PT-BR, testes unitários em `src/state.rs`, logs com `tracing`.

Entidades expostas (ver [Entidades](#entidades)):

- `light.luz_da_sala`
- `light.luz_do_quarto`
- `climate.ar_condicionado_sala`
- `sensor.temperatura_sala`

---

## Arquitetura

```
                         comandos (cliques / +−)        WebSocket ws://<host>:3030/ws
   Navegador (planta baixa HTML/SVG + JS)  ────────────────►
       ▲  ▲                                                   │
       │  │ estado sincronizado (broadcast)                   ▼
       │  │                                        ┌──────────────────────────┐
       │  │                                        │  Controlador Rust (Axum) │  :3030  HTTP + WS + estáticos
       │  │                                        │  estado em memória (RwLock)        │
       │  │  leituras do sensor simulado           │  MQTT client (rumqttc)             │
       │  └────────────────────────────────────────│  reconexão automática (2 s)        │
       │   WebSocket                               └────────────┬─────────────┘
       │                                                        │ publica retained / assina comandos (QoS 1)
       │                                                        ▼
       │                                          ┌──────────────────────────┐
       │                                          │  Mosquitto (MQTT)        │  :1883  anônimo local, sem persistência
       │                                          └────────────┬─────────────┘
       │                                                       │
       │                                                       ▼
       │   painel + automações                    ┌──────────────────────────┐
       └──────────────────────────────────────────│  Home Assistant          │  :8123
                                                  │  MQTT Discovery + regras │
                                                  └──────────────────────────┘
```

**Fluxo de um comando (exemplo: ligar a luz da sala no Home Assistant):**

1. HA publica `ON` em `casa/sala/luz/set` (QoS 1).
2. Rust assina o tópico, valida o payload e atualiza o estado em memória (`App::apply`).
3. Se o estado mudou, Rust publica `ON` retained em `casa/sala/luz/state` e avisa os navegadores por WebSocket.
4. HA, assinante de `casa/sala/luz/state`, reflete o novo estado; a planta baixa também.

Comandos vindos da planta baixa seguem o mesmo caminho, mas entram por WebSocket (`{"type":"toggle","device":...}`) em vez de MQTT. O **sensor de temperatura vive no navegador**: a cada 2 s ele envia `{"type":"temperature","value":...}` por WebSocket; o Rust guarda, publica em `casa/sala/temperatura/state` e repassa ao HA.

**Portas:**

| Serviço | Porta | Observação |
|---------|-------|------------|
| Rust (HTTP + WebSocket + estáticos) | `3030` | `0.0.0.0:3030` por padrão; env `HTTP_ADDR` |
| Mosquitto (MQTT) | `1883` | `listener 1883`, `allow_anonymous true`, `persistence false` |
| Home Assistant | `8123` | imagem `ghcr.io/home-assistant/home-assistant:stable` |

**Variáveis de ambiente do binário Rust:**

| Variável | Padrão | Função |
|----------|--------|--------|
| `MQTT_HOST` | `127.0.0.1` | host do broker MQTT |
| `MQTT_PORT` | `1883` | porta do broker MQTT |
| `HTTP_ADDR` | `0.0.0.0:3030` | endereço de bind do servidor HTTP/WebSocket |
| `RUST_LOG` | `info` | filtro de logs (`tracing-subscriber`, formato `EnvFilter`) |

**MQTT Discovery:** ao conectar (e a cada `homeassistant/status` = `online`) o Rust publica discovery retained e republica todos os estados. Dispositivo único **Casa Simulada** (`identifiers: ["casa_simulada"]`, fabricante `UTFPR, Paradigmas de Linguagens`, modelo `Simulador MQTT`). Também limpa o discovery antigo `homeassistant/switch/casa_ar_sala/config` com payload vazio retained. Ver [docs/arquitetura.md](docs/arquitetura.md) e [docs/mqtt.md](docs/mqtt.md).

---

## Requisitos

- **Rust** (toolchain `stable` recente; `edition = "2024"`; testado com `rustc`/`cargo` 1.95.0) + `cargo`.
- **Docker** + **Docker Compose v2** (`docker compose`, não `docker-compose`). Sobe `eclipse-mosquitto:latest` e `ghcr.io/home-assistant/home-assistant:stable`. Na primeira execução o Compose baixa as imagens (precisa de rede só para isso); depois roda offline.
- **Navegador moderno** com JavaScript e WebSocket habilitados (planta baixa em `http://localhost:3030`, Home Assistant em `http://localhost:8123`). Nenhum plugin.
- **Offline:** simulador 100% local. Sem nuvem, sem CDN, sem chamadas externas, sem credenciais; broker anônimo só em `localhost`. **Node não é necessário para rodar**; só para `node --check` no desenvolvimento. Ver [docs/frontend.md](docs/frontend.md).

---

## Quickstart

```bash
cd casa-inteligente

# 1. Subir broker MQTT (Mosquitto) e Home Assistant (detached)
docker compose up -d

# 2. (opcional) verificar que os 17 testes passam
cargo test

# 3. Em outro terminal, compilar e rodar o controlador Rust
cargo run
```

- **Planta baixa:** `http://localhost:3030`
- **Home Assistant:** `http://localhost:8123`

**Primeira execução no Home Assistant:** conclua o cadastro inicial (onboarding) e vincule o MQTT (passo a passo em [Vincular o MQTT no Home Assistant](#vincular-o-mqtt-no-home-assistant-primeira-execução)). Assim que conectar, os 4 dispositivos aparecem sozinhos. Depois você pode ligar/desligar pela planta baixa, pelo painel do HA ou publicar MQTT manualmente. Clique num dispositivo na planta; cada mudança vai ao broker e volta confirmada.

**Parar:** `Ctrl+C` no `cargo run`; `docker compose down` para derrubar os containers. Os volumes são bind mounts (`./mosquitto`, `./homeassistant`): `down` não apaga nada em disco; o MQTT não guarda estado (`persistence false`) e o HA guarda a configuração em `homeassistant/.storage/` (não editar).

**SELinux:** em hosts com SELinux enforcing (ex.: openSUSE), o `docker-compose.yml` já monta os volumes com `:Z`. **Não remova.** Ver [SELinux `:Z`](#selinux-z).

**Desenvolvimento:** `cargo build`, `cargo test`, `node --check static/app.js`. A pasta `static/` é servida **ao vivo**, sem rebuild; editar o frontend e dar **F5**. Ver [Desenvolvimento](#desenvolvimento) e [Frontend sem rebuild / F5](#frontend-sem-rebuild--f5).

---

## Vincular o MQTT no Home Assistant (primeira execução)

A conexão com o broker **não** é feita em `configuration.yaml`: desde 2023 ela só existe pelo *config flow* da interface. O `homeassistant/configuration.yaml` versionado **não** inclui broker MQTT; isso é manual na primeira execução.

1. Acesse `http://localhost:8123` e conclua o cadastro inicial (dono da casa).
2. Vá em **Configurações > Dispositivos e serviços > Adicionar integração**.
3. Procure por **MQTT** e preencha:
   - **Broker**: `mosquitto` (nome do serviço no Compose; `localhost` também funciona se o HA estiver no mesmo host, mas `mosquitto` é o correto dentro da rede Docker)
   - **Porta**: `1883`
   - **Usuário** e **Senha**: em branco (acesso anônimo local)
4. Confirme. Assim que conectar, os **4 dispositivos** aparecem em **Dispositivos e serviços > Casa Simulada**, mais o helper `input_boolean.termostato_automatico` (`mdi:thermostat-auto`).

A configuração da integração MQTT fica salva em `homeassistant/.storage/`. **Não edite `.storage/` manualmente.** O simulador detecta `homeassistant/status` = `online` e republica discovery + estados automaticamente (inclusive se o HA reiniciar depois do Rust). Ver [docs/home-assistant.md](docs/home-assistant.md).

---

## Entidades

Todas criadas por **MQTT Discovery** (retained) sob o dispositivo **Casa Simulada**. `unique_id` / `default_entity_id` estáveis:

| Entidade | Tipo | Nome | Tópicos (comando / estado) | Payload |
|----------|------|------|----------------------------|---------|
| `light.luz_da_sala` | `light` | Luz da Sala | `casa/sala/luz/set` / `casa/sala/luz/state` | `ON`/`OFF` |
| `light.luz_do_quarto` | `light` | Luz do Quarto | `casa/quarto/luz/set` / `casa/quarto/luz/state` | `ON`/`OFF` |
| `climate.ar_condicionado_sala` | `climate` | Ar-Condicionado da Sala | modo `casa/sala/ar/mode/set` / `casa/sala/ar/mode/state`; alvo `casa/sala/ar/temperature/set` / `casa/sala/ar/temperature/state`; atual `casa/sala/temperatura/state` | modo `off`/`cool`; alvo número 18-30 °C passo 0.5 |
| `sensor.temperatura_sala` | `sensor` | Temperatura da Sala | (só estado) `casa/sala/temperatura/state` | número °C, `device_class: temperature`, `state_class: measurement`, unidade `°C` |

- **Ar-condicionado** é `climate.ar_condicionado_sala`, **não** `switch.ar_condicionado_sala`. O Rust apaga a entidade `switch` antiga no discovery.
- Helper adicional (não vem do MQTT): `input_boolean.termostato_automatico`, definido em `homeassistant/configuration.yaml`, usado pela automação de termostato.
- Dispositivos controláveis no Rust (`Device`): `living_room_light`, `bedroom_light`, `living_room_ac` (snake_case; os mesmos valores `data-device` no SVG e no `ClientMessage::Toggle`).

---

## Termostato

Ar-condicionado `climate.ar_condicionado_sala`, modos **`off`** / **`cool`**, setpoint manual **18 a 30 °C**, passo **0.5 °C**, padrão inicial **24 °C**. No navegador, o painel `ALVO` tem botões **+/−** (passo 0.5, clampa 18-30, não aciona o toggle do ar). O ar resfria em direção ao setpoint e **para ao atingir o alvo**.

- **Setpoint manual:** você escolhe a temperatura (HA, MQTT em `casa/sala/ar/temperature/set`, ou +/− na planta); o ar resfria até atingir o setpoint. Comando de temperatura **nunca desliga** o ar.
- **Termostato ativável:** `input_boolean.termostato_automatico` ("Termostato automático"), definido em `homeassistant/configuration.yaml`. Com o termostato **ligado**, a automação `ligar_ar_quando_quente` ("Ligar o ar quando a sala passar de 28 °C", `mode: single`) dispara quando `sensor.temperatura_sala` passa de **28 °C**, só se `input_boolean.termostato_automatico` está `on` **e** `climate.ar_condicionado_sala` está `off`, e então `climate.turn_on` + `climate.set_temperature` para **24 °C**. **Não há automação de desligar:** o ar **não desliga sozinho**; com o termostato **desligado**, só comandos manuais agem. Ver `homeassistant/automations.yaml`.
- **Anti-gelar:** setpoint mínimo **18 °C**; o ar para de resfriar ao atingir o setpoint e não há desligamento automático que o force a gelar a sala.

**Sensor de temperatura (simulado no navegador):** sem ar, a sala esquenta em direção a **30 °C**; com ar ligado, esfria em direção ao setpoint; passo **0.35 °C por tique de 2 s**, nunca ultrapassa o alvo; leitura padrão inicial **25,0 °C**. O Rust valida (não finito ignorado), clampa **5..45 °C**, arredonda **0,1 °C**, publica `casa/sala/temperatura/state` com **1 casa decimal** e repassa ao HA. Na UI, cores/leitura de `SENSOR SALA`: `cold` < 24, `warm` 24-28, `hot` > 28. Ver [docs/frontend.md](docs/frontend.md).

---

## MQTT (tópicos e comandos)

Prefixo `casa/`. **QoS 1** (`AtLeastOnce`). Estados publicados pelo Rust são **retained**. Client id `casa-simulador`, keep-alive 5 s, `clean_session(true)`, reconexão automática a cada 2 s; ao reconectar, re-assina e republica discovery + estados. **Comandos inválidos ou repetidos são ignorados** (sem eco); estado só publica em transição real.

**Assinados pelo Rust (comandos; nunca `/state`):**

| Tópico | Payload | Efeito |
|--------|---------|--------|
| `casa/sala/luz/set` | `ON`/`OFF` | liga/desliga luz da sala |
| `casa/quarto/luz/set` | `ON`/`OFF` | liga/desliga luz do quarto |
| `casa/sala/ar/mode/set` | `off`/`cool` | modo do ar-condicionado |
| `casa/sala/ar/temperature/set` | número (vírgula ou ponto; 18-30; passo 0.5) | setpoint do ar |
| `homeassistant/status` | `online` | republica discovery + todos os estados |

**Payloads de luz:** `ON`/`OFF`, `1`/`0`, `true`/`false`, `LIGAR`/`DESLIGAR`, sem diferença de maiúsculas/minúsculas, com trim. Inválido ignorado.

**Payloads do ar (modo):** `off`/`cool` (sem diferença de caixa), `ON`→`cool`, `OFF`→`off`, `1`→`cool`, `0`→`off`, `true`→`cool`, `false`→`off`. `heat`, vazio e inválido ignorado. Estado publicado `off`/`cool`.

**Payloads de temperatura:** número UTF-8, `24`, `24.5`, `24,5` aceitos; clamp 18..30; arredonda ao passo 0.5; não finito/inválido ignorado; `NaN`/`inf` rejeitado; estado publicado com 1 casa decimal (ex.: `24.0`).

**Publicados pelo Rust (retained):**

| Tópico | Payload | Quem assina |
|--------|---------|-------------|
| `casa/sala/luz/state` | `ON`/`OFF` | HA + navegadores (via Rust) |
| `casa/quarto/luz/state` | `ON`/`OFF` | HA + navegadores (via Rust) |
| `casa/sala/ar/mode/state` | `off`/`cool` | HA |
| `casa/sala/ar/temperature/state` | número °C 1 casa decimal (padrão `24.0`) | HA |
| `casa/sala/temperatura/state` | número °C 1 casa decimal (sensor; padrão `25.0`; clamp 5-45) | HA (`sensor.temperatura_sala`, `current_temperature_topic` do climate) |

**Discovery (retained):** `homeassistant/light/casa_luz_sala/config`, `homeassistant/light/casa_luz_quarto/config`, `homeassistant/climate/casa_ar_sala/config`, `homeassistant/sensor/casa_temperatura_sala/config`; limpeza `homeassistant/switch/casa_ar_sala/config` (payload vazio). Climate: `modes: ["off","cool"]`, `min_temp: 18`, `max_temp: 30`, `temp_step: 0.5`, `temperature_unit: "C"`, `mode_command_topic`/`mode_state_topic`, `temperature_command_topic`/`temperature_state_topic`, `current_temperature_topic`. Ver [docs/mqtt.md](docs/mqtt.md).

**WebSocket (`ws://<host>:3030/ws`, não é MQTT):** cliente→servidor `{"type":"toggle","device":"living_room_light"|"bedroom_light"|"living_room_ac"}`, `{"type":"temperature","value":<f32>}`, `{"type":"set_ac_target","value":<f32>}`; servidor→cliente `{"type":"state","state":{...},"origin":"conexao"|"ressincronizacao"|"planta baixa"|"sensor"|"home assistant"}`. Estado: `living_room_light`, `bedroom_light`, `living_room_ac`, `living_room_temperature`, `living_room_ac_target`, `ac_target_temperature`. Snapshot inicial no connect; reenvio em `Lagged`. Ver [docs/frontend.md](docs/frontend.md).

---

## Comandos de teste e monitoramento

Todos usam o container `casa-mosquitto`. (Se você tiver `mosquitto_sub`/`mosquitto_pub` no host, `-h localhost` funciona direto.)

**Monitorar todo o tráfego MQTT em tempo real** (`#` wildcard, `-v` mostra tópico):

```bash
docker exec -it casa-mosquitto mosquitto_sub -h localhost -t '#' -v
```

**Monitorar um tópico específico:**

```bash
docker exec -it casa-mosquitto mosquitto_sub -h localhost -t 'casa/sala/luz/state' -v
docker exec -it casa-mosquitto mosquitto_sub -h localhost -t 'casa/sala/temperatura/state' -v
```

**Enviar comandos manuais pelo broker** (o estado muda na planta baixa e no Home Assistant):

```bash
# Luzes
docker exec casa-mosquitto mosquitto_pub -h localhost -t casa/sala/luz/set -m ON
docker exec casa-mosquitto mosquitto_pub -h localhost -t casa/sala/luz/set -m OFF
docker exec casa-mosquitto mosquitto_pub -h localhost -t casa/quarto/luz/set -m ON
docker exec casa-mosquitto mosquitto_pub -h localhost -t casa/quarto/luz/set -m OFF

# Ar-condicionado: modo
docker exec casa-mosquitto mosquitto_pub -h localhost -t casa/sala/ar/mode/set -m cool
docker exec casa-mosquitto mosquitto_pub -h localhost -t casa/sala/ar/mode/set -m off

# Ar-condicionado: setpoint (18-30, passo 0.5; vírgula ou ponto)
docker exec casa-mosquitto mosquitto_pub -h localhost -t casa/sala/ar/temperature/set -m 24
docker exec casa-mosquitto mosquitto_pub -h localhost -t casa/sala/ar/temperature/set -m 22.5
```

**Logs do controlador Rust** (tracing; `RUST_LOG` para verbosidade, ex.: `RUST_LOG=debug cargo run`) e dos containers:

```bash
docker logs -f casa-mosquitto
docker logs -f casa-homeassistant
```

**Testes automatizados (Rust):** `cargo test` (17 testes unitários em `src/state.rs`, offline, sem broker/rede/navegador). Ver [Desenvolvimento](#desenvolvimento).

---

## Desenvolvimento

Requisitos: Rust `stable` recente + `cargo`; **Node** opcional só para checar sintaxe JS; Docker/Compose para o quickstart completo. Código em inglês, comentários em **PT-BR**.

```bash
# Rodar o controlador (compila e executa; broker em MQTT_HOST:MQTT_PORT ou 127.0.0.1:1883)
cargo run

# Compilar (debug)
cargo build

# Compilar (release, opcional)
cargo build --release

# Testes unitários (17/17; puro, sem broker, sem rede, sem navegador)
cargo test

# Checar sintaxe do JavaScript do frontend (não substitui rodar no navegador; não exige build)
node --check static/app.js
```

- `cargo run` precisa do Mosquitto disponível; sem broker o Rust sobe a página e tenta reconectar a cada 2 s, avisando no log. O HA só reflete o estado após o vínculo MQTT.
- Editar **`src/`**: reiniciar `cargo run`. Editar **`static/`**: só **F5**. Ver [Frontend sem rebuild / F5](#frontend-sem-rebuild--f5).
- `static/` **não** exige Node, bundler nem CDN; `app.js` é JS puro. `node --check` é só validação de sintaxe no terminal.
- Logs com `tracing`; `RUST_LOG` (default `info`), ex.: `RUST_LOG=casa_inteligente=debug`.
- Variáveis: `MQTT_HOST`, `MQTT_PORT`, `HTTP_ADDR`, `RUST_LOG`.
- Não commitar `target/`, `.storage/`, logs do HA; ver `.gitignore`. Ver [docs/desenvolvimento.md](docs/desenvolvimento.md).

---

## Frontend sem rebuild / F5

- `static/` é **servido ao vivo do disco** a cada requisição (`tokio::fs::read_to_string`), sem `cargo build`, sem Node, sem watch, sem CDN. Edite `index.html`, `app.js` ou `style.css` e dê **F5** no navegador.
- Rotas: `GET /` (`index.html`), `GET /app.js`, `GET /style.css`, `GET /ws` (WebSocket). `STATIC_DIR` = `<CARGO_MANIFEST_DIR>/static`.
- **Fallback embutido:** se o arquivo faltar no disco, serve cópia compilada com `include_str!` no binário; por isso recompilar só é necessário para congelar uma versão nova do fallback, não para iterar.
- WebSocket **reconecta sozinho** com backoff (`min(500 * 2^tentativas, 5000)` ms); snapshot inicial ao conectar; F5 preserva estado real. Origin `conexao` no primeiro snapshot.
- `node --check static/app.js` valida sintaxe sem rodar; a app em si não precisa de Node. Ver [docs/frontend.md](docs/frontend.md).

---

## SELinux `:Z`

Em hosts com **SELinux enforcing** (ex.: **openSUSE**), o `docker-compose.yml` monta volumes com a flag **`:Z`**:

- `./mosquitto/mosquitto.conf:/mosquitto/config/mosquitto.conf:ro,Z` (Mosquitto; `ro` + `Z`)
- `./homeassistant:/config:Z` (Home Assistant)

`:Z` faz o Docker **reetiquetar** (`chcon`) o arquivo/pasta com um rótulo privado do container para o processo conseguir ler/escrever sob SELinux. **Não remova `:Z`.** Sem ele, containers falham com `Permission denied` em `mosquitto.conf`, `.storage`, `automations.yaml`, etc. Use `:Z` (exclusivo a este container), não `:z`, quando nenhum outro container compartilha o mesmo volume. A flag `ro` do Mosquitto é separada e independe de `:Z`. Em hosts sem SELinux é inofensivo. (Nunca edite `.storage/`, `.obsidian`, etc.; reetiquetar não é editar.) Ver [docs/home-assistant.md](docs/home-assistant.md).

---

## Estrutura de pastas

```
casa-inteligente/
├── Cargo.toml                 # pacote casa-inteligente 0.1.0, edition 2024, Axum/rumqttc/Serde/Tokio/tracing
├── Cargo.lock
├── docker-compose.yml         # Mosquitto :1883 + Home Assistant :8123, volumes :Z, restart unless-stopped
├── README.md
├── docs/                      # documentação detalhada (ver Documentação)
├── mosquitto/
│   └── mosquitto.conf         # listener 1883, allow_anonymous true, persistence false
├── homeassistant/             # montado em /config do HA; timezone America/Sao_Paulo; unit_system metric
│   ├── configuration.yaml     # nome Casa Inteligente, onboarding, input_boolean.termostato_automatico, !include automations.yaml
│   ├── automations.yaml       # ligar_ar_quando_quente (termostato ativável; só liga; não desliga)
│   └── ...                    # .storage/, .cache/, blueprints/, tts/, www/, logs, locks gerados pelo HA (não editar)
├── src/                       # controlador Rust (inglês; comentários PT-BR)
│   ├── main.rs                # boot, env (MQTT_HOST/MQTT_PORT/HTTP_ADDR/RUST_LOG), bind HTTP, spawn MQTT
│   ├── app.rs                 # App: estado RwLock, apply/set_ac_target/temperature, publish retained QoS1, broadcast WS
│   ├── mqtt.rs                # cliente rumqttc, COMMAND_TOPICS, homeassistant/status, MQTT Discovery, reconexão 2 s
│   ├── state.rs               # HouseState, Device, parsing (parse_command/parse_ac_mode/parse_temperature), clamps, ServerMessage/ClientMessage, testes
│   └── web.rs                 # HTTP estático (/, /app.js, /style.css; fallback include_str!) + WebSocket /ws
└── static/                    # servido ao vivo; sem build; F5
    ├── index.html             # planta baixa SVG (sala + quarto, dispositivos, SENSOR SALA, painel ALVO +/−)
    ├── app.js                 # simulação física + WebSocket; JS puro
    └── style.css
```

---

## Documentação

- [docs/README.md](docs/README.md): índice da documentação
- [docs/arquitetura.md](docs/arquitetura.md): arquitetura, fluxos, portas, discovery, reconexão
- [docs/mqtt.md](docs/mqtt.md): tópicos, payloads, QoS, retained, discovery, exemplos
- [docs/home-assistant.md](docs/home-assistant.md): vínculo MQTT, entidades, termostato, `.storage`, SELinux
- [docs/frontend.md](docs/frontend.md): planta baixa, `static/` ao vivo, F5, WebSocket, simulação
- [docs/desenvolvimento.md](docs/desenvolvimento.md): `cargo test`, `node --check`, `cargo run`, `cargo build`, estilo, ambiente

**Segurança local:** broker MQTT anônimo e sem TLS por escolha consciente para demo 100% local/offline; **não expor portas 1883/8123/3030 à internet**. Ver `mosquitto/mosquitto.conf`. Em produção exigiria autenticação/TLS.
