# MQTT

## Arquitetura

O projeto roda 100% offline. Não há nuvem, broker remoto nem autenticação MQTT.

```text
Home Assistant / mosquitto_pub / mosquitto_sub
                         |
                         v
              Mosquitto 127.0.0.1:1883
                         ^
                         |
              Rust casa-simulador (rumqttc)
```

O simulador Rust usa o client id `casa-simulador`. A variável `MQTT_HOST` define o broker e o padrão é `127.0.0.1`. A variável `MQTT_PORT` define a porta e o padrão é `1883`. O Home Assistant conectado à mesma rede Compose pode usar `mosquitto` como hostname do broker. O Compose expõe `1883:1883`.

A lógica de comando passa por `App::apply` ou `App::set_ac_target`: valida o payload, atualiza o estado em memória, publica a confirmação no `/state` e avisa os navegadores. Comandos inválidos e comandos que não mudam nada não publicam um novo estado. A leitura de temperatura é publicada no tópico próprio e não passa por um tópico de comando.

## Broker local

O serviço `mosquitto` usa `eclipse-mosquitto:latest`, container `casa-mosquitto`, porta host `1883`, porta interna `1883` e `restart: unless-stopped`. A configuração em `mosquitto/mosquitto.conf` é:

```text
listener 1883
allow_anonymous true
persistence false
```

Portanto:

- não informe usuário nem senha;
- não use TLS nesta configuração;
- não há persistência em disco no Mosquitto;
- `persistence false` não remove a retenção em memória do broker enquanto ele está rodando;
- em produção isso seria inseguro, mas aqui é uma escolha consciente para uma demo local offline.

O app assina e publica com QoS 1 (`QoS::AtLeastOnce`). Ele usa `clean_session(true)`. Ao receber `ConnAck`, assina novamente os tópicos de comando, publica o discovery e republica todos os estados. Em erro de conexão, tenta novamente depois de 2 s. Keep alive é de 5 s.

## Tópicos exatos

Separação `/set` vs `/state`:

| Função | Tópico de comando | Tópico de estado |
|---|---|---|
| Luz da sala | `casa/sala/luz/set` | `casa/sala/luz/state` |
| Luz do quarto | `casa/quarto/luz/set` | `casa/quarto/luz/state` |
| Ar-condicionado, modo | `casa/sala/ar/mode/set` | `casa/sala/ar/mode/state` |
| Ar-condicionado, setpoint | `casa/sala/ar/temperature/set` | `casa/sala/ar/temperature/state` |
| Temperatura medida da sala | sem tópico de comando | `casa/sala/temperatura/state` |

O app assina somente os quatro tópicos de comando acima e `homeassistant/status`. Não assina `/state`, não usa wildcard e nunca publica em `/set`. Isso evita loop de eco: uma mudança gera uma confirmação, não um comando de volta. Nos testes manuais, não use `-r` em `/set`.

Não existe `casa/sala/temperatura/set`. `casa/sala/temperatura/state` é somente leitura, publicado pelo simulador. O sensor simulado aceita leitura interna limitada a `5..45` °C e arredonda a uma casa decimal antes de publicar.

## Payloads

Os payloads MQTT são strings UTF-8, não objetos JSON. Espaços nas pontas são removidos e a comparação de palavras é case-insensitive em ASCII.

### Luzes

Tópicos de comando:

- `casa/sala/luz/set`
- `casa/quarto/luz/set`

Comandos aceitos:

| Liga | Desliga |
|---|---|
| `ON` | `OFF` |
| `1` | `0` |
| `true` | `false` |

Para luzes, o código também aceita `LIGAR` e `DESLIGAR`, com case-insensitive. São payloads de texto, não JSON `true`/`false`. Exemplos válidos: `ON`, `on`, `OFF`, `off`, `1`, `0`, `true`, `TRUE`, `false`, `FALSE`. Payload vazio, UTF-8 inválido ou palavra desconhecida é ignorado com aviso no log. Se o estado já era o mesmo, não há nova publicação.

Estado publicado:

- `ON`
- `OFF`

### Ar-condicionado

Tópico de modo: `casa/sala/ar/mode/set`.

Modos reais: `off` e `cool`. `cool` é ligado, `off` é desligado. Não há `heat`, `auto`, `fan_only`, `dry` nem outros modos.

Comandos aceitos no `/mode/set`:

| Liga, `cool` | Desliga, `off` |
|---|---|
| `cool` | `off` |
| `ON` | `OFF` |
| `1` | `0` |
| `true` | `false` |

`COOL`, `ON`, `OFF`, `TRUE`, `FALSE`, etc. funcionam por case-insensitive. `ON`, `1` e `true` são equivalentes a `cool`; `OFF`, `0` e `false` são equivalentes a `off`. `heat`, `auto`, payload vazio ou inválido é ignorado. Se o modo já era o mesmo, não há nova publicação.

Estado publicado em `casa/sala/ar/mode/state`:

- `cool`
- `off`

### Setpoint do ar-condicionado

Tópico de comando: `casa/sala/ar/temperature/set`.
Tópico de estado: `casa/sala/ar/temperature/state`.

O payload é um número em texto, com ponto ou vírgula decimal: `24`, `24.0`, `24.5`, `24,5`. Espaços nas pontas são aceitos. Valores são limitados a `18..30` °C inclusive, arredondados ao passo `0.5`, e o estado é publicado com uma casa decimal, por exemplo `24.0`, `24.5`, `30.0`. Valores não numéricos, vazios, `NaN`, infinitos ou inválidos são ignorados. Valor fora da faixa é trazido para o limite. No-op repetido não republica. Mudar o setpoint nunca liga nem desliga o ar-condicionado. Não existe comando separado para `temperature/state`.

O setpoint padrão é `24.0`. O climate anuncia `min_temp=18`, `max_temp=30`, `temp_step=0.5`, `temperature_unit=C`. O app mantém `living_room_ac_target` e também atualiza `ac_target_temperature` no estado interno.

### Temperatura medida

Tópico: `casa/sala/temperatura/state`.

Payload: número com uma casa decimal, por exemplo `25.0`, `26.5`, publicado como string. O `climate` usa este tópico em `current_temperature_topic`. O sensor usa `unit_of_measurement=°C`, `device_class=temperature`, `state_class=measurement`. Este tópico não aceita comandos.

## MQTT Discovery

O Home Assistant MQTT Discovery é automático. O app publica JSON retained com QoS 1 nos tópicos `homeassistant/<component>/<object_id>/config`.

Tópicos exatos:

- `homeassistant/light/casa_luz_sala/config`
- `homeassistant/light/casa_luz_quarto/config`
- `homeassistant/climate/casa_ar_sala/config`
- `homeassistant/sensor/casa_temperatura_sala/config`

Discovery é republicado ao conectar no broker e quando `homeassistant/status` recebe exatamente `online`. `homeassistant/status=online` nesta documentação significa publicar payload `online` no tópico `homeassistant/status`. Outros payloads, inclusive `offline`, são ignorados nesse handler. `homeassistant/status` não é um tópico de comando de dispositivo.

### Entidades criadas

| Entidade | `unique_id` | Tipo | `default_entity_id` |
|---|---|---|---|
| Luz da Sala | `casa_luz_sala` | `light` | `light.luz_da_sala` |
| Luz do Quarto | `casa_luz_quarto` | `light` | `light.luz_do_quarto` |
| Ar-Condicionado da Sala | `casa_ar_sala` | `climate` | `climate.ar_condicionado_sala` |
| Temperatura da Sala | `casa_temperatura_sala` | `sensor` | `sensor.temperatura_sala` |

O `default_entity_id` é uma sugestão inicial do Home Assistant; renomear a entidade pode exigir ajustar automações. As automações versionadas usam `sensor.temperatura_sala` e `climate.ar_condicionado_sala`.

Todos os dispositivos compartilham este `device`:

```json
{
  "identifiers": ["casa_simulada"],
  "name": "Casa Simulada",
  "manufacturer": "UTFPR, Paradigmas de Linguagens",
  "model": "Simulador MQTT",
  "sw_version": "versão do pacote em tempo de compilação"
}
```

O valor `sw_version` é preenchido com `CARGO_PKG_VERSION`, não é uma string fixa nesta documentação. O nome `Casa Simulada` é o dispositivo agrupador; os nomes das entidades são os listados acima.

### Payload das luzes

```json
{
  "name": "Luz da Sala",
  "unique_id": "casa_luz_sala",
  "default_entity_id": "light.luz_da_sala",
  "command_topic": "casa/sala/luz/set",
  "state_topic": "casa/sala/luz/state",
  "payload_on": "ON",
  "payload_off": "OFF",
  "device": { "identifiers": ["casa_simulada"] }
}
```

A luz do quarto é análoga, com `name=Luz do Quarto`, `unique_id=casa_luz_quarto`, `default_entity_id=light.luz_do_quarto`, `command_topic=casa/quarto/luz/set`, `state_topic=casa/quarto/luz/state`. Na mensagem real, `device` contém o objeto completo descrito acima, não somente `identifiers`.

### Payload do climate

```json
{
  "name": "Ar-Condicionado da Sala",
  "unique_id": "casa_ar_sala",
  "default_entity_id": "climate.ar_condicionado_sala",
  "modes": ["off", "cool"],
  "mode_command_topic": "casa/sala/ar/mode/set",
  "mode_state_topic": "casa/sala/ar/mode/state",
  "temperature_command_topic": "casa/sala/ar/temperature/set",
  "temperature_state_topic": "casa/sala/ar/temperature/state",
  "current_temperature_topic": "casa/sala/temperatura/state",
  "min_temp": 18,
  "max_temp": 30,
  "temp_step": 0.5,
  "temperature_unit": "C",
  "device": { "identifiers": ["casa_simulada"] }
}
```

Na mensagem real, `device` contém o objeto completo descrito acima. `modes` é exatamente `["off", "cool"]`. `current_temperature_topic` é `casa/sala/temperatura/state`.

Antes de anunciar o `climate`, o app publica uma remoção de discovery legado com payload vazio retained em `homeassistant/switch/casa_ar_sala/config`, para apagar uma entidade antiga `switch`. Depois publica o `climate` em `homeassistant/climate/casa_ar_sala/config`.

### Payload do sensor

```json
{
  "name": "Temperatura da Sala",
  "unique_id": "casa_temperatura_sala",
  "default_entity_id": "sensor.temperatura_sala",
  "state_topic": "casa/sala/temperatura/state",
  "unit_of_measurement": "°C",
  "device_class": "temperature",
  "state_class": "measurement",
  "device": { "identifiers": ["casa_simulada"] }
}
```

Na mensagem real, `device` contém o objeto completo descrito acima.

## Retenção

- Discovery em `homeassistant/.../config`: retained.
- `/state`: retained.
- `casa/sala/temperatura/state`: retained.
- `casa/sala/ar/temperature/state`: retained.
- Payload retained no `homeassistant/switch/casa_ar_sala/config` vazio: retained, para remover discovery antigo.
- `/set`: o app não publica em comando e não republica o próprio comando. Nos exemplos, `mosquitto_pub` não usa `-r`.
- O app não assina `/state`, portanto não reage ao próprio eco.
- Comando no-op é ignorado e não gera publicação, exceto que o app ainda pode republicar tudo ao conectar ou receber `homeassistant/status=online`.
- Ao `ConnAck`, `publish_all_states` republica os quatro estados, o setpoint e a temperatura.
- Ao `homeassistant/status=online`, discovery e todos os estados são republicados.
- O Mosquitto tem `persistence false`: retenção não é gravada em disco. Se o broker reiniciar, espera o app republicar; ao conectar, o app faz isso.
- Se o app reiniciar, o estado em memória volta ao padrão e é republicado. O estado retained antigo pode ser substituído pela nova publicação.
- QoS 1 não equivale a exatamente-uma-entrega; republicação existe para restaurar estado.

Estados padrão do app: luzes `OFF`, ar `off`, temperatura medida `25.0`, setpoint `24.0`.

## Testes com mosquitto_sub e mosquitto_pub

Pré-requisito: Mosquitto rodando em `127.0.0.1:1883`, sem usuário e senha, broker local sem TLS, e o simulador conectado para produzir estados.

### Observar tudo

```sh
mosquitto_sub -h 127.0.0.1 -p 1883 -t '#' -v
```

Outro terminal para publicar comandos. Não é preciso autenticação.

### Discovery retained

```sh
mosquitto_sub -h 127.0.0.1 -p 1883 -t 'homeassistant/#' -v
```

Mensagens retained são entregues assim que a assinatura é feita. Para capturar só uma:

```sh
mosquitto_sub -h 127.0.0.1 -p 1883 -t 'homeassistant/climate/casa_ar_sala/config' -v -C 1
```

### Luz da sala

```sh
mosquitto_sub -h 127.0.0.1 -p 1883 -t 'casa/sala/luz/state' -v
```

```sh
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'casa/sala/luz/set' -m 'ON'
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'casa/sala/luz/set' -m 'OFF'
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'casa/sala/luz/set' -m '1'
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'casa/sala/luz/set' -m '0'
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'casa/sala/luz/set' -m 'true'
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'casa/sala/luz/set' -m 'false'
```

Esperado no `/state`: `ON` ou `OFF`, retained. Não aparece um `/set` novo publicado pelo app. Repetir o mesmo comando não gera nova transição.

### Luz do quarto

```sh
mosquitto_sub -h 127.0.0.1 -p 1883 -t 'casa/quarto/luz/state' -v
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'casa/quarto/luz/set' -m 'ON'
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'casa/quarto/luz/set' -m 'OFF'
```

### Ar-condicionado

```sh
mosquitto_sub -h 127.0.0.1 -p 1883 -t 'casa/sala/ar/#' -v
mosquitto_sub -h 127.0.0.1 -p 1883 -t 'casa/sala/temperatura/state' -v
```

```sh
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'casa/sala/ar/mode/set' -m 'cool'
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'casa/sala/ar/mode/set' -m 'off'
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'casa/sala/ar/mode/set' -m 'ON'
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'casa/sala/ar/mode/set' -m 'OFF'
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'casa/sala/ar/mode/set' -m '1'
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'casa/sala/ar/mode/set' -m '0'
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'casa/sala/ar/mode/set' -m 'true'
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'casa/sala/ar/mode/set' -m 'false'
```

Esperado no `casa/sala/ar/mode/state`: `cool` ou `off`, retained.

Setpoint:

```sh
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'casa/sala/ar/temperature/set' -m '24'
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'casa/sala/ar/temperature/set' -m '24.5'
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'casa/sala/ar/temperature/set' -m '24,5'
mosquitto_sub -h 127.0.0.1 -p 1883 -t 'casa/sala/ar/temperature/state' -v -C 1
```

Exemplos de normalização, conforme `clamp_ac_target`: `17` vira `18.0`, `31` vira `30.0`, `24.25` vira `24.5`, `23.4` vira `23.5`. `abc`, vazio, `NaN`, `inf`, `-inf` são ignorados. Mudar setpoint não muda `casa/sala/ar/mode/state`.

### Ler estado retained

```sh
mosquitto_sub -h 127.0.0.1 -p 1883 -t 'casa/sala/luz/state' -v -C 1
mosquitto_sub -h 127.0.0.1 -p 1883 -t 'casa/sala/ar/mode/state' -v -C 1
mosquitto_sub -h 127.0.0.1 -p 1883 -t 'casa/sala/ar/temperature/state' -v -C 1
mosquitto_sub -h 127.0.0.1 -p 1883 -t 'casa/sala/temperatura/state' -v -C 1
```

### Forçar republicação do Home Assistant

```sh
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'homeassistant/status' -m 'online'
```

Com um assinante em `homeassistant/#` ou `casa/#`, observa-se nova publicação retained de discovery e estados. Este comando não é um `/set` e não liga nem desliga dispositivos.

### Payload inválido

```sh
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'casa/sala/luz/set' -m 'talvez'
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'casa/sala/ar/mode/set' -m 'heat'
mosquitto_pub -h 127.0.0.1 -p 1883 -t 'casa/sala/ar/temperature/set' -m 'abc'
```

Nenhum dos três altera estado nem publica `/state`.
