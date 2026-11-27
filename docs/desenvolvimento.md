# Desenvolvimento, Casa Inteligente

Prático: pré-requisitos, comandos, testes, build, compose, SELinux, estrutura, troubleshooting, checks. Não commita nada. Não editar `README.md`, `src/`, `static/`, `homeassistant/`, `mosquitto/`, `docker-compose.yml`, `Cargo.toml`, `Cargo.lock`, `.git`, `.storage`. Código em inglês; comentários em PT-BR; sem travessão.

## Pré-requisitos

- **Rust** toolchain recente com `cargo`, `rustc`, `rustfmt`, `clippy` opcional; projeto `edition = "2024"`, pacote `casa-inteligente 0.1.0`. `rustup` recomendado; versão suficiente para edição 2024. `Cargo.lock` versionado; não editar.
- Dependências `Cargo.toml` (não editar): `axum 0.8.9` (feature `ws`), `rumqttc 0.25.1`, `serde 1.0.229` (derive), `serde_json 1.0.154`, `tokio 1.54.1` (full), `tracing 0.1.44`, `tracing-subscriber 0.3.23` (env-filter). Sem Node no runtime.
- **Docker** ou **Podman** com `docker compose` / `podman compose` para Mosquitto + Home Assistant (`docker-compose.yml`, não editar). Imagens `eclipse-mosquitto:latest`, `ghcr.io/home-assistant/home-assistant:stable`. Rede local; portas `1883`, `8123`, `3030`.
- **Node** opcional **só** para `node --check static/app.js`; a aplicação não usa Node, sem `package.json`, sem CDN.
- **mosquitto-clients** opcional dentro do container (`mosquitto_sub`, `mosquitto_pub`); não precisa no host.
- Navegador para `http://localhost:3030`; Home Assistant `http://localhost:8123`.
- Linux; SELinux (ex.: openSUSE enforcing) considerado no compose com `:Z`; ver SELinux.

## Estrutura de pastas

```
casa-inteligente/
├── Cargo.toml            # binário Rust, edição 2024 (não editar)
├── Cargo.lock            # (não editar, não commitar mudanças novas)
├── README.md             # visão geral original (não editar)
├── docker-compose.yml    # mosquitto + homeassistant (não editar)
├── src/
│   ├── main.rs           # bootstrap tokio, env, axum, spawn MQTT
│   ├── app.rs            # App: RwLock<HouseState>, AsyncClient, broadcast(64)
│   ├── mqtt.rs           # rumqttc, reconnect 2s, discovery, retained
│   ├── state.rs          # HouseState, Device, payloads, testes puros
│   └── web.rs            # rotas /, /app.js, /style.css, /ws; include_str!
├── static/               # sem build; lido do disco a cada request; editar + F5
│   ├── index.html        # SVG viewBox 0 0 1000 620, SALA/QUARTO, painéis
│   ├── app.js            # WS, contratos, física, stopPropagation
│   └── style.css         # paleta, .on, painéis, SVG
├── mosquitto/
│   └── mosquitto.conf    # config local anônima (não editar)
├── homeassistant/        # config HA versionada (não editar); .storage gerado
│   └── .storage/         # runtime HA, gitignored, NÃO commitar
├── docs/                 # só esta documentação (novo)
│   ├── README.md
│   ├── arquitetura.md
│   ├── frontend.md
│   └── desenvolvimento.md
└── target/               # build Rust, gitignored
```

`static/` precisa existir no build para `include_str!`; não mover. `STATIC_DIR` aponta para `CARGO_MANIFEST_DIR/static` em runtime. Fallback embutido só se arquivo faltar no disco.

## Comandos

### Subir infra local

```bash
docker compose up -d          # mosquitto :1883 + homeassistant :8123
# podman compose up -d        # equivalente com Podman
docker compose ps
docker compose logs -f mosquitto
docker compose down           # parar; não usar down -v sem backup
```

`docker-compose.yml` não é modificado; `mosquitto` anônimo local; HA `TZ=America/Sao_Paulo`, `restart: unless-stopped`, `depends_on`. `homeassistant/.storage/` é criado em runtime.

### Controlador Rust

```bash
cargo run                     # debug, serve http://localhost:3030
cargo run --release
cargo build                   # debug
cargo build --release         # target/release/casa-inteligente
cargo test
cargo fmt --check             # se usar rustfmt
cargo clippy                  # opcional
```

Abrir `http://localhost:3030`. Sequência recomendada: `docker compose up -d`, em outro terminal `cargo run`, abrir planta baixa `:3030` e HA `:8123`. Sem broker, Rust sobe HTTP e tenta MQTT reconectar a cada 2 s; sem MQTT conectado publicações são perdidas com `warn` mas UI funciona em memória.

### Variáveis de ambiente

- `MQTT_HOST` padrão `127.0.0.1` (no compose integrado usar nome do serviço se rodar Rust no mesmo container rede; local `mosquitto` se host for `mosquitto`).
- `MQTT_PORT` padrão `1883`, parse u16; inválido cai em 1883.
- `HTTP_ADDR` padrão `0.0.0.0:3030`.
- `RUST_LOG` para `tracing_subscriber::EnvFilter`, padrão `info`, ex. `RUST_LOG=debug`, `RUST_LOG=casa_inteligente=debug`, `RUST_LOG=info`. `with_target(false)`, formato compacto.

### Frontend ao vivo

Editar `static/index.html`, `static/app.js`, `static/style.css`, F5; **sem `cargo build`**; `cargo run` só uma vez. Check `node --check static/app.js`. Ver [Frontend](frontend.md).

### MQTT manual (container mosquitto)

```bash
docker exec -it casa-mosquitto mosquitto_sub -h localhost -t '#' -v
docker exec casa-mosquitto mosquitto_sub -h localhost -t '#' -v

docker exec casa-mosquitto mosquitto_pub -h localhost -t casa/sala/luz/set -m ON
docker exec casa-mosquitto mosquitto_pub -h localhost -t casa/quarto/luz/set -m ON
docker exec casa-mosquitto mosquitto_pub -h localhost -t casa/sala/luz/set -m OFF
docker exec casa-mosquitto mosquitto_pub -h localhost -t casa/quarto/luz/set -m OFF
docker exec casa-mosquitto mosquitto_pub -h localhost -t casa/sala/ar/mode/set -m cool
docker exec casa-mosquitto mosquitto_pub -h localhost -t casa/sala/ar/mode/set -m off
docker exec casa-mosquitto mosquitto_pub -h localhost -t casa/sala/ar/temperature/set -m 24
docker exec casa-mosquitto mosquitto_pub -h localhost -t casa/sala/ar/temperature/set -m 24,5
```

Assinar `#`, ver retained `/state`, discovery `homeassistant/...`. Não publicar em `/state` esperando comando; Rust nunca assina `/state`. Ver tópicos em [Arquitetura](arquitetura.md).

## Home Assistant (não editar pasta; só usar UI)

1. `docker compose up -d`, `cargo run`.
2. `http://localhost:8123`, cadastro inicial.
3. **Configurações > Dispositivos e serviços > Adicionar integração > MQTT**: Broker `mosquitto` (host `mosquitto` no container; `localhost`/`127.0.0.1` se HA e broker no mesmo host; neste compose `mosquitto`), Porta `1883`, usuário/senha em branco. No compose, `depends_on` não garante broker pronto, só ordem.
4. Aparecem em **Dispositivos > Casa Simulada**: `light.luz_da_sala`, `light.luz_do_quarto`, `climate.ar_condicionado_sala`, `sensor.temperatura_sala`, 4 dispositivos; mais helper `input_boolean.termostato_automatico`. Ar é `climate`, não `switch`. `homeassistant/` versionado; `.storage` gerado não commitar. Discovery republicado em `ConnAck` e `homeassistant/status=online`. Setpoint 18..30 passo 0.5; `off`/`cool`. Termostato só liga ar >28 -> setpoint 24, não desliga; ver README original e pasta HA, não editada.

## Testes

```bash
cargo test
node --check static/app.js
```

- `cargo test`: testes em `src/state.rs` `#[cfg(test)]`, puros sem broker/rede/navegador. Cobre `Device::from_command_topic`, payloads `ON/OFF/1/0/true/false/LIGAR/DESLIGAR`, inválidos, só transições, dispositivos independentes, clamp 5..45 + 1 decimal, `ac_mode_payload off/cool`, `parse_ac_mode` `COOL/ON/1/TRUE/OFF/0/FALSE`, `parse_temperature` vírgula/ponto 18..30 passo 0.5 rejeita `NaN`/`inf`, `clamp_ac_target`, `HouseState` serializa snake_case `living_room_ac_target`, `ClientMessage::SetAcTarget` `{"type":"set_ac_target","value":24.5}`. Sem teste automatizado de WS/MQTT/frontend; verificar manualmente com `mosquitto_sub`, `mosquitto_pub`, browser, `node --check`.
- Não criar arquivos de teste novos sem pedido; não modificar testes para esconder falha. Checks de docs: sem travessão, só arquivos `docs/`, não commitar.

## Build

```bash
cargo build
cargo build --release
```

Binário `target/debug/casa-inteligente` / `target/release/casa-inteligente`. `target/` gitignored. `include_str!("../static/...")` embute `static/index.html`, `app.js`, `style.css` no binário no build como **fallback**; runtime prefere disco `CARGO_MANIFEST_DIR/static`; sem `cargo build` para editar `static/`. `CARGO_MANIFEST_DIR` em tempo de compilação; pasta `static/` em runtime. Nenhum asset externo. `Cargo.lock` não editar.

## Docker Compose

`docker compose up -d`, `docker compose down`, `docker compose logs`. Serviços `mosquitto`, `homeassistant`; `container_name casa-mosquitto`, `casa-homeassistant`; `restart: unless-stopped`. Ports `1883:1883`, `8123:8123`. Volumes `./mosquitto/mosquitto.conf:/mosquitto/config/mosquitto.conf:ro,Z`, `./homeassistant:/config:Z`. `TZ=America/Sao_Paulo`. Comentário no compose: acesso anônimo de propósito, demo local sem nuvem/credenciais. `:Z` reetiqueta para SELinux; **não remover**. Rust não está no compose; roda `cargo run` no host apontando `MQTT_HOST=mosquitto` ou `127.0.0.1` conforme rede. `.gitignore` cobre `homeassistant/.storage/`, `.cloud`, `.cache`, `.HA_VERSION`, `home-assistant_v2.db*`, logs, `deps`, `tts`, `backups`, `target`. Não commitar `.storage`.

## SELinux

Hosts SELinux (ex.: openSUSE **enforcing**). `docker-compose.yml` já usa `:Z` em volumes montados; `:Z` reetiqueta arquivo/pasta para container; `:ro,Z` no `mosquitto.conf`. **Não remova `:Z`.** Sem isso containers podem não ler `mosquitto.conf` nem escrever `homeassistant/`. Com Podman rootless, mesmo root no host pode falhar dentro; `:Z` é o mecanismo aqui. Não tocar `.stfolder`/`.obsidian` etc; neste projeto só pastas montadas acima. `homeassistant/.storage` criado pelo container; gitignored. Se permissão negada, inspecionar SELinux (`getenforce`, `ls -lZ`), restaurar com `restorecon`, não desligar SELinux silenciosamente; `down` + `up` recria label. Não editar `docker-compose.yml`. (Vault regra de não mexer em `.storage` vale.)

## Troubleshooting

- **Porta 3030 em uso**: `HTTP_ADDR=127.0.0.1:3031 cargo run`; panic `não consegui abrir ...`; ver `ss -tlnp`.
- **Porta 1883 em uso / broker não sobe**: `docker compose ps`, `docker compose logs mosquitto`, outro mosquitto local; `MQTT_HOST`/`MQTT_PORT` corretos; `docker compose down` sem `-v`.
- **`MQTT desconectado ... tentando de novo em 2 s`**: broker down, host/porta errado, SELinux bloqueando `mosquitto.conf`, clean session; Rust continua; `mosquitto_sub` testa broker; `RUST_LOG=debug`.
- **`MQTT ainda não conectado; publicação perdida`**: publicação antes do `ConnAck` ou broker down; espere reconexão; estados republicados ao `ConnAck`. Estado em memória não perdido no Rust, mas MQTT retained perdido no broker se broker reiniciou sem persistência; `publish_all_states` republica.
- **`falha ao publicar no MQTT`**: cliente conectado mas `publish` erro; `warn`; verificar broker.
- **Payload inválido ignorado**: luzes só `ON/OFF/1/0/true/false/LIGAR/DESLIGAR`; ar `off/cool` + equivalentes; alvo numérico 18..30, vírgula/ponto, `NaN`/`inf` rejeitado; WS JSON `type` exato snake_case; `device` exato. `warn` `payload inválido ignorado` / `mensagem inválida do navegador`.
- **Comando repetido não faz nada**: `HouseState::set` só transição; `set_ac_target` repetido ignorado; `temperature` igual ignorado; `comando ignorado (estado já era este)`. Esperado.
- **F5 sem ver mudança**: arquivo salvo em `static/` correto; `STATIC_DIR`; cache browser desativar; se arquivo removido cai `include_str!` versão do build; `node --check`; Content-Type; servidor `cargo run` rodando; porta `:3030`. `cargo build` só para `src/`/fallback.
- **JS não funciona**: `node --check static/app.js`; console; WS `/ws` `ws://host/ws`; status `reconectando…`; servidor up; `origin`; ids intactos; `stopPropagation` não removido; `foreignObject` `xmlns`. `send` silencioso se não `OPEN`.
- **Painel movido mas MQTT quebrou**: se renomeou id/class/`data-device` ou removeu `stopPropagation`, restaurar; mover só `transform="translate(x y)"`. Ver [Frontend](frontend.md).
- **Setpoint não muda**: `set_ac_target` não `toggle`; 18..30 passo 0.5; botão `disabled` nos limites; `stopPropagation`; servidor clampa; `living_room_ac_target` não `living_room_ac`; mudar alvo não liga ar. `AC_TARGET_STEP=0.5`. 
- **Ar não resfria**: `living_room_ac` `cool`; `toggle living_room_ac`; `living_room_ac_target` 18..30; física no navegador `AMBIENT_TEMPERATURE=30 STEP=0.35 TICK_MS=2000`; para no setpoint; nunca abaixo 18; `casa/sala/ar/mode/set cool`; `casa/sala/ar/temperature/set`. Sem automação de desligar no HA.
- **Home Assistant sem entidades**: integração MQTT adicionada; broker `mosquitto`; porta `1883`; vazio auth; `casa-simulada`; discovery; `RUST_LOG`; `homeassistant/status online`; antigo `switch.casa_ar_sala` removido retained; `climate.ar_condicionado_sala`. Não editar `homeassistant/`. `.storage` não commitar. Reiniciar HA republica em `homeassistant/status`.
- **HA conectado mas UI stale**: `publish_all_states`, `ConnAck`, retained; WS `ressincronizacao`; F5; `RUST_LOG=debug`.
- **SELinux nega**: `getenforce`, `ls -lZ`, `:Z` intacto, `restorecon`, `down`/`up`, não `setenforce 0`. Volume `homeassistant` `:Z`, `mosquitto` `ro,Z`.
- **WebSocket Lagged**: `navegador atrasado; reenviando estado`, snapshot `ressincronizacao`; reduzir carga; capacidade 64.
- **`cargo test` falha**: rodar `cargo test`, ver teste; não alterar teste para passar; `cargo clean` só se build corrompido.
- **`node --check` falha**: sintaxe JS; não precisa Node runtime; caminho `static/app.js`.
- **`.storage` aparece no git status**: não commitar; `homeassistant/.storage/` gitignored; `target/` gitignored; não `git add -f`. Esta tarefa não commita.
- **Home Assistant `.storage`**: não ler/editar/criar aqui; gerado; `homeassistant/` não editar; `.storage` off-limits.

## Checks

Antes de considerar pronto (nenhum commit; só verificar):

```bash
node --check static/app.js
cargo test
cargo build
docker compose config      # valida compose sem subir, se quiser
```

- `node --check static/app.js`: sintaxe JS; Node só para check; sem Node no runtime.
- `cargo test`: testes puros; sem broker.
- Sem travessão: não usar travessão em docs, comentários, código; usar hífen `-`, vírgula, dois pontos, reescrever; **sem travessão**. Comentários PT-BR; código em inglês.
- Não commitar `.storage`: `homeassistant/.storage/` gitignored; não `git add`; não criar `.storage`; `.gitignore` já cobre `homeassistant/.storage/`, `homeassistant/.cloud/`, `homeassistant/.cache/`, `homeassistant/.HA_VERSION`, `homeassistant/home-assistant_v2.db*`, `homeassistant/home-assistant.log*`, `homeassistant/deps/`, `homeassistant/tts/`, `homeassistant/backups/`, `/target`. Não commitar `target/`. Não commitar segredos; broker anônimo local; HA `.storage` pode ter segredos; não editar.
- Não commitar esta documentação sem pedido; usuário pediu só criar `docs/`, sem commit. Não tocar `README.md`, `src/`, `static/`, `homeassistant/`, `mosquitto/`, `docker-compose.yml`, `Cargo.toml`, `Cargo.lock`, `.git`, `.storage`. Só `docs/README.md`, `docs/arquitetura.md`, `docs/frontend.md`, `docs/desenvolvimento.md`. Nenhum outro arquivo criado.

## Ver também

- [Arquitetura](arquitetura.md)
- [Frontend](frontend.md)
- [Índice](README.md)
- `README.md` original, `Cargo.toml`, `docker-compose.yml`, `src/*.rs`, `static/*` (leitura para confirmar; não editar)
