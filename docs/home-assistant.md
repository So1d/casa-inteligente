# Home Assistant

## Visão geral

O projeto é 100% offline. O `docker-compose.yml` sobe dois serviços, sem dependência de nuvem:

| Serviço | Imagem | Container | Porta | Persistência |
|---|---|---|---|---|
| `mosquitto` | `eclipse-mosquitto:latest` | `casa-mosquitto` | `1883:1883` | `./mosquitto/mosquitto.conf:/mosquitto/config/mosquitto.conf:ro,Z`, `persistence false` no broker |
| `homeassistant` | `ghcr.io/home-assistant/home-assistant:stable` | `casa-homeassistant` | `8123:8123` | `./homeassistant:/config:Z` |

`homeassistant` tem `depends_on: mosquitto`, `TZ=America/Sao_Paulo`, `restart: unless-stopped`. Mosquitto tem `restart: unless-stopped`. A porta HTTP do Home Assistant é `8123`, não `1883`. O broker MQTT é `1883`. O Compose não inclui o simulador Rust como serviço; ele é iniciado separadamente e precisa conseguir alcançar o broker.

## Subir com Compose

Na raiz do projeto:

```sh
docker compose -f docker-compose.yml up -d
docker compose ps
```

Em instalações com o binário legado `docker-compose`, o equivalente é:

```sh
docker-compose -f docker-compose.yml up -d
docker-compose ps
```

Abra `http://localhost:8123`. Na primeira execução, `onboarding` permite criar a conta do dono da casa. Não há conta, token ou senha pré-configurada neste repositório.

Para parar sem apagar dados:

```sh
docker compose down
```

Não use `down -v` para parar normalmente. `down -v` remove volumes. Aqui a persistência principal do Home Assistant é bind mount em `./homeassistant`, especialmente `homeassistant/.storage/`. O Mosquitto tem `persistence false`, então não conta com persistência em disco do broker.

## Configuração manual do MQTT na primeira execução

O vínculo com o broker MQTT não é feito em `homeassistant/configuration.yaml`. O comentário no arquivo informa que, desde 2023, ele só existe pelo config flow da interface. Não adicione uma chave `mqtt:` com broker neste YAML.

Fluxo na interface:

1. `Configurações`
2. `Dispositivos e serviços`
3. `Adicionar integração`
4. `MQTT`
5. Broker: `mosquitto`
6. Porta: `1883`
7. Usuário: vazio
8. Senha: vazio
9. Sem TLS, sem certificado e sem autenticação

Em inglês, a navegação é `Settings` > `Devices & services` > `Add integration` > `MQTT`. A escolha de hostname depende de onde o Home Assistant roda:

- container `casa-homeassistant` na rede Compose: broker `mosquitto`, porta `1883`;
- Home Assistant fora do Compose, no mesmo host: `localhost`, `127.0.0.1` ou `mosquitto`, dependendo da rede;
- Home Assistant em outra máquina: IP ou hostname da máquina que publica `1883`.

O que é confirmado pelo repositório é serviço `mosquitto`, container `casa-mosquitto`, porta `1883`, `allow_anonymous true`, sem usuário e sem senha. Em outra topologia, use o endereço real do broker. Não invente credenciais.

O simulador Rust usa `MQTT_HOST`, padrão `127.0.0.1`, e `MQTT_PORT`, padrão `1883`. Se ele rodar na mesma rede Compose, `MQTT_HOST=mosquitto` é o hostname do serviço. Se rodar no host com o broker exposto em `1883`, `127.0.0.1:1883` funciona conforme o mapeamento. Não há `mqtt:` no YAML porque a integração fica no config flow.

## MQTT Discovery

Não é preciso criar manualmente `light`, `climate` ou `sensor` no YAML. O simulador publica JSON retained em `homeassistant/.../config`, e o Home Assistant cria as entidades por MQTT Discovery.

Discovery republicado ao conectar e ao receber `homeassistant/status=online`. `homeassistant/status=online` significa payload `online` no tópico `homeassistant/status`, não um tópico literal chamado `homeassistant/status=online`.

## Entidades

### Criadas por discovery

| Entidade | Origem | Comportamento |
|---|---|---|
| `light.luz_da_sala` | `homeassistant/light/casa_luz_sala/config` | `command_topic=casa/sala/luz/set`, `state_topic=casa/sala/luz/state`, `payload_on=ON`, `payload_off=OFF` |
| `light.luz_do_quarto` | `homeassistant/light/casa_luz_quarto/config` | `command_topic=casa/quarto/luz/set`, `state_topic=casa/quarto/luz/state`, `payload_on=ON`, `payload_off=OFF` |
| `climate.ar_condicionado_sala` | `homeassistant/climate/casa_ar_sala/config` | `modes=["off","cool"]`, `mode_command_topic=casa/sala/ar/mode/set`, `mode_state_topic=casa/sala/ar/mode/state`, `temperature_command_topic=casa/sala/ar/temperature/set`, `temperature_state_topic=casa/sala/ar/temperature/state`, `current_temperature_topic=casa/sala/temperatura/state` |
| `sensor.temperatura_sala` | `homeassistant/sensor/casa_temperatura_sala/config` | `state_topic=casa/sala/temperatura/state`, `unit_of_measurement=°C`, `device_class=temperature`, `state_class=measurement` |

Todas pertencem ao dispositivo `casa_simulada`, `Casa Simulada`. O discovery `default_entity_id` sugere os ids acima. A automação versionada usa `sensor.temperatura_sala` e `climate.ar_condicionado_sala`; renomear entidades sem ajustar a automação quebra a referência.

### Climate `climate.ar_condicionado_sala`

- modos: `off`, `cool`;
- `off` desliga;
- `cool` liga resfriamento;
- `min_temp=18`;
- `max_temp=30`;
- `temp_step=0.5`;
- `temperature_unit=C`;
- `current_temperature_topic=casa/sala/temperatura/state`;
- `temperature_state_topic=casa/sala/ar/temperature/state`;
- setpoint padrão `24.0`;
- comando MQTT `casa/sala/ar/temperature/set`;
- no-op repetido, payload inválido e valor fora de faixa tratado conforme `src/state.rs` não geram nova transição indevida. Valor fora de faixa é clampado a `18..30` quando numérico; payload inválido é ignorado; mudar setpoint nunca desliga o ar.

Ações comuns do Home Assistant:

```yaml
action: climate.turn_on
target: { entity_id: climate.ar_condicionado_sala }
```

```yaml
action: climate.turn_off
target: { entity_id: climate.ar_condicionado_sala }
```

```yaml
action: climate.set_hvac_mode
target: { entity_id: climate.ar_condicionado_sala }
data: { hvac_mode: cool }
```

```yaml
action: climate.set_temperature
target: { entity_id: climate.ar_condicionado_sala }
data: { temperature: 24 }
```

`climate.turn_off` corresponde ao modo `off`. `climate.turn_on` liga em `cool` para este climate. `climate.set_temperature` altera só o setpoint, não o modo. A automação abaixo não usa `climate.turn_off`.

### `input_boolean.termostato_automatico`

`configuration.yaml` define:

```yaml
input_boolean:
  termostato_automatico:
    name: Termostato automático
    icon: mdi:thermostat-auto
```

Id da entidade: `input_boolean.termostato_automatico`. Estado `on` habilita a automação; estado `off` bloqueia a condição. Desligar o toggle não desliga `climate.ar_condicionado_sala` e não envia `off` ao ar-condicionado. Não há `initial` no YAML; não assuma um estado inicial versionado. O estado runtime fica em `.storage`.

## YAML versionado

### `homeassistant/configuration.yaml`

Conteúdo mínimo confirmado:

```yaml
homeassistant:
  name: Casa Inteligente
  latitude: -25.3444
  longitude: -54.0694
  elevation: 350
  unit_system: metric
  temperature_unit: C
  time_zone: America/Sao_Paulo

# Necessário no primeiro boot para criar a conta do dono da casa.
onboarding:

frontend:
api:
config:

input_boolean:
  termostato_automatico:
    name: Termostato automático
    icon: mdi:thermostat-auto

automation: !include automations.yaml
```

Não há `mqtt:` neste arquivo. As chaves `frontend`, `api` e `config` são incluídas no arquivo. `automation` inclui `automations.yaml`. O MQTT é configurado na interface.

### `homeassistant/automations.yaml`

Automação versionada `ligar_ar_quando_quente`:

```yaml
- id: ligar_ar_quando_quente
  alias: "Ligar o ar quando a sala passar de 28 °C"
  description: "Termostato ativável: só liga quando está ligado; não desliga sozinho."
  mode: single
  triggers:
    - trigger: numeric_state
      entity_id: sensor.temperatura_sala
      above: 28
  conditions:
    - condition: state
      entity_id: input_boolean.termostato_automatico
      state: "on"
    - condition: state
      entity_id: climate.ar_condicionado_sala
      state: "off"
  actions:
    - action: climate.turn_on
      target: { entity_id: climate.ar_condicionado_sala }
    - action: climate.set_temperature
      target: { entity_id: climate.ar_condicionado_sala }
      data: { temperature: 24 }
```

No YAML, `state: "on"` e `state: "off"` são strings, não booleanos. `above: 28` é numérico. O alias contém `°C`, o nome `Termostato automático` contém `á`; isso é YAML UTF-8.

## `ligar_ar_quando_quente`

Comportamento exato do YAML:

- gatilho `numeric_state` em `sensor.temperatura_sala`;
- `above: 28`: dispara somente acima de 28 °C, não em exatamente 28;
- condição `input_boolean.termostato_automatico` igual a `"on"`;
- condição `climate.ar_condicionado_sala` igual a `"off"`;
- `mode: single`;
- ação `climate.turn_on` em `climate.ar_condicionado_sala`;
- ação `climate.set_temperature` com `temperature: 24`;
- não existe `climate.turn_off`, `climate.set_hvac_mode` para `off`, `below`, `for`, histerese nem `climate.turn_on` condicional adicional.

Só liga acima de 28 se o `input_boolean.termostato_automatico` está `on` e o ar-condicionado está `off`. Setpoint aplicado: `24`, que no MQTT é `24.0`. Como a condição exige `climate... state == "off"`, não reseta para 24 quando já está `cool`. Não desliga sozinho. Se a temperatura cair abaixo de 28, nada é desligado. Se o toggle for `off`, novas execuções são bloqueadas, mas o ar que já está ligado não é desligado. Se estiver `cool`, a condição `"off"` falha. Só uma ação manual, outra automação, comando MQTT `casa/sala/ar/mode/set=off` ou `climate.turn_off` muda para `off`. Descreva como `não desliga sozinho`, não como termostato completo.

A sintaxe `casa/sala/ar/mode/set=off` acima é notação de tópico e payload para MQTT, não uma chave YAML. O comando MQTT real é tópico `casa/sala/ar/mode/set`, payload `off`.

## Anti-gelar

Anti-gelar não está implementado na automação `ligar_ar_quando_quente` nem em outra automação versionada. O que existe é:

- ligação apenas por `above: 28`;
- condição de toggle `on`;
- condição de ar `off`;
- `climate.turn_on`;
- `climate.set_temperature` para `24`;
- sem `below`;
- sem `climate.turn_off`;
- sem desligamento por frio;
- sem `climate.set_temperature` para `min_temp`;
- sem `for`, `hysteresis`, `hvac_mode` extra nem guarda de temperatura mínima;
- sem proteção de hardware anti-gelar nos arquivos lidos.

No simulador, `min_temp=18`, `max_temp=30` e `temp_step=0.5` são limites do setpoint do ar-condicionado, não anti-gelar do ambiente. Setpoint `18` não protege um cômodo frio, e `cool` não aquece. A leitura `casa/sala/temperatura/state` interna é limitada a `5..45`, mas isso também não é anti-gelar.

Para anti-gelar, é preciso automação ou hardware separado, com limiar próprio e ação explícita. Não atribua esse comportamento a `ligar_ar_quando_quente`. Não há limiar anti-gelar definido no repositório. Qualquer automação adicional deve ser testada e não contradizer a condição `climate.ar_condicionado_sala state == "off"`.

## `.storage`

`.storage` não deve ser versionado. O `.gitignore` confirma `homeassistant/.storage/`, entre outros artefatos runtime. `.storage` é gerado e mantido pelo Home Assistant, pode conter estado interno, integrações, registros, restauração, tokens e outras informações sensíveis. Não commite, não edite manualmente, não apague sem backup e não tente versionar como configuração. Também não leia nem modifique `.storage` como parte da documentação. O MQTT vinculado na UI pode ficar no `.storage` local; por isso cada ambiente precisa repetir o config flow.

Não gravar secrets em YAML público. Como o broker é anônimo e local, não há senha MQTT a versionar. Credenciais do Home Assistant não são definidas no `docker-compose.yml`; contas são criadas no onboarding e estado fica em `.storage`. Se o projeto usar integrações que exigem token, esses tokens pertencem ao ambiente local e não a Git. `.storage` não versionar é especialmente importante para não vazar tokens.

## SELinux

O projeto documenta SELinux em openSUSE enforcing. O Compose usa sufixos de volume:

```text
./mosquitto/mosquitto.conf:/mosquitto/config/mosquitto.conf:ro,Z
./homeassistant:/config:Z
```

- `:Z` reetiqueta o arquivo ou diretório para uso pelo container no SELinux; é o `:Z` maiúsculo, não confundir com `:z`, que não aparece aqui.
- `:ro` no `mosquitto.conf` deixa a configuração somente leitura no container; SELinux não substitui permissões Unix.
- `./homeassistant` precisa ser gravável pelo container, porque o Home Assistant escreve `.storage`, logs e cache. Não use `:ro` nesse bind.
- `:Z` não resolve problema de dono/grupo, permissão de arquivo, espaço em disco ou broker inacessível. Ajuste ownership conforme a imagem e a política do host.
- Em SELinux enforcing, não desliga SELinux para resolver montagem. Mantenha `:Z`, recrie o container e verifique logs. O Compose acima não usa `--privileged` nem `security_opt` extra.
- Bind mount sobre pasta já montada pode exigir reetiquetagem; recriar container é preferível a editar `.storage`.
- `persistence false` no Mosquitto é escolha de protocolo/armazenamento do broker e não é exceção SELinux.

Comandos de diagnóstico dependem da distro e não estão no arquivo; não trate `setenforce 0`, `chcon` genérico ou `restorecon` genérico como configuração do projeto. A configuração exata fornecida é `:ro,Z` para `mosquitto.conf` e `:Z` para `./homeassistant`. Não edite `.storage` nem `.git` para aplicar SELinux.

## Resumo operacional

1. subir `docker compose up -d`;
2. abrir `http://localhost:8123`;
3. onboarding;
4. adicionar integração MQTT manualmente;
5. broker `mosquitto`, porta `1883`, sem auth, sem TLS;
6. confirmar discovery nos quatro tópicos `homeassistant/.../config`;
7. iniciar o simulador Rust com `MQTT_HOST`/`MQTT_PORT` corretos;
8. `input_boolean.termostato_automatico` ligar se quiser `ligar_ar_quando_quente`;
9. validar `sensor.temperatura_sala`, `climate.ar_condicionado_sala`, setpoint `24`, modo `cool`, setpoint 18..30 passo 0.5;
10. não versionar `.storage`;
11. em SELinux, manter `:Z` e `:ro,Z`;
12. não contar `ligar_ar_quando_quente` como anti-gelar.
