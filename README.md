# Casa Inteligente (Simulador MQTT)

Simulador offline de automação residencial com **Rust** (controlador e ponte MQTT/WebSocket), **Mosquitto** (broker MQTT), **Home Assistant** (regras e painel) e uma planta baixa em HTML/SVG servida direto pelo binário.

## Arquitetura

- `casa/{comodo}/{dispositivo}/set`: canal de comando das luzes (Home Assistant publica, Rust assina).
- `casa/{comodo}/{dispositivo}/state`: canal de estado retained das luzes (Rust publica, Home Assistant assina).
- `casa/sala/ar/mode/set` / `casa/sala/ar/mode/state`: comando e estado do ar-condicionado (`off`/`cool`).
- `casa/sala/ar/temperature/set` / `casa/sala/ar/temperature/state`: setpoint de temperatura (18-30 °C, passo 0.5).
- `casa/sala/temperatura/state`: leituras do sensor simulado no navegador.
- Porta `3030`: servidor HTTP + WebSocket embutido no Rust.
- Porta `1883`: broker Mosquitto (acesso anônimo local).
- Porta `8123`: interface web do Home Assistant.

As entidades (`light.luz_da_sala`, `light.luz_do_quarto`, `climate.ar_condicionado_sala` e `sensor.temperatura_sala`) são criadas automaticamente via MQTT Discovery, somando 4 dispositivos em **Casa Simulada**, mais o helper `input_boolean.termostato_automatico`. O ar-condicionado agora é `climate.ar_condicionado_sala` (não `switch.ar_condicionado_sala`). O termostato ativável em `homeassistant/automations.yaml` só liga o ar; não desliga sozinho.

## Como subir

1. Suba o broker e o Home Assistant:

```bash
docker compose up -d
```

Em hosts com SELinux (ex.: openSUSE enforcing), o `docker-compose.yml` já usa `:Z` nos volumes montados para reetiquetar os arquivos; não remova.

2. Em outro terminal, compile e rode o controlador em Rust:

```bash
cargo run
```

3. Abra a planta baixa em `http://localhost:3030` e o Home Assistant em `http://localhost:8123`.

## Vincular o MQTT no Home Assistant (primeira execução)

Desde as versões recentes do Home Assistant, a conexão com o broker é configurada pela interface web (fica salva em `homeassistant/.storage/`):

1. Acesse `http://localhost:8123` e conclua o cadastro inicial.
2. Vá em **Configurações > Dispositivos e serviços > Adicionar integração**.
3. Procure por **MQTT** e preencha:
   - **Broker**: `mosquitto`
   - **Porta**: `1883`
   - Usuário e senha em branco.
4. Assim que conectar, os 4 dispositivos aparecem em **Dispositivos > Casa Simulada** (mais o helper `input_boolean.termostato_automatico`).

## Termostato

O ar-condicionado é `climate.ar_condicionado_sala`, com modos `off`/`cool` e setpoint manual de 18 a 30 °C (passo 0.5).

- **Setpoint manual**: você escolhe a temperatura; o ar resfria até atingir o setpoint.
- **Termostato ativável**: `input_boolean.termostato_automatico` (definido em `homeassistant/configuration.yaml`).
  - Com o termostato **ligado**, a automação `ligar_ar_quando_quente` só liga o ar quando a sala passa de 28 °C e o ar está `off`, ajustando o setpoint para 24 °C. **Não há automação de desligar**: o ar não desliga sozinho.
  - Com o termostato **desligado**, o ar só obedece comandos manuais; a automação não age.
- **Anti-gelar**: o setpoint não pode ficar abaixo de 18 °C e o ar para de resfriar ao atingir o setpoint; não há desligamento automático que o force a gelar a sala.

## Testes unitários

```bash
cargo test
```

## Comandos de teste e monitoramento no terminal

Monitorar todo o tráfego MQTT em tempo real:

```bash
docker exec -it casa-mosquitto mosquitto_sub -h localhost -t '#' -v
```

Enviar comandos manuais pelo broker (o estado muda na planta baixa e no Home Assistant):

```bash
docker exec casa-mosquitto mosquitto_pub -h localhost -t casa/sala/luz/set -m ON
docker exec casa-mosquitto mosquitto_pub -h localhost -t casa/quarto/luz/set -m ON
docker exec casa-mosquitto mosquitto_pub -h localhost -t casa/sala/ar/mode/set -m cool
docker exec casa-mosquitto mosquitto_pub -h localhost -t casa/sala/ar/mode/set -m off
docker exec casa-mosquitto mosquitto_pub -h localhost -t casa/sala/ar/temperature/set -m 24
```
