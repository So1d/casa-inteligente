# Frontend, Casa Inteligente

Planta baixa em HTML/SVG + JavaScript puro, servida pelo binário Rust. Sem Node, sem CDN, sem framework, sem build de frontend. O frontend **não conhece MQTT nem o Home Assistant**: fala só com o Rust por WebSocket; toda integração MQTT é feita pelo servidor (`src/mqtt.rs`, `src/app.rs`). Código em inglês; comentários em PT-BR; sem travessão.

Arquivos: `static/index.html`, `static/app.js`, `static/style.css`. Rotas: `GET /`, `GET /app.js`, `GET /style.css`, `GET /ws`.

## Servidor estático ao vivo, editar e F5 sem `cargo build`

`src/web.rs::serve_static` lê `static/<arquivo>` do disco **a cada requisição** (`tokio::fs::read_to_string`); `STATIC_DIR` é `concat!(env!("CARGO_MANIFEST_DIR"), "/static")`, isto é, a pasta `static/` do projeto no momento da execução, não copia no build. `Content-Type`: `text/html; charset=utf-8`, `text/javascript; charset=utf-8`, `text/css; charset=utf-8`. Sem cache control extra; recarregar (F5) busca arquivo novo.

Se o arquivo não existir no disco ou falhar a leitura, cai no `fallback` embutido no binário no momento da compilação:

- `INDEX_HTML = include_str!("../static/index.html")`
- `APP_JS = include_str!("../static/app.js")`
- `STYLE_CSS = include_str!("../static/style.css")`

Consequência prática:

- `cargo run` uma vez; editar `static/index.html`, `static/app.js`, `static/style.css`; **F5 no navegador**; sem `cargo build`.
- O binário só precisa ser recompilado se mudar `src/`, `Cargo.toml` ou se quiser atualizar o **fallback** embutido.
- Remover arquivo de `static/` não quebra: serve o embutido. A pasta precisa existir no disco no caminho de build para `include_str!` compilar.
- Check de sintaxe JS sem Node no navegador: `node --check static/app.js` (Node só para checar; a app não precisa de Node).

## SVG

`<svg viewBox="0 0 1000 620" role="img" aria-label="Planta baixa da casa">` dentro de `<main>`; CSS `svg { width: min(100%, 1100px); height: auto; }`. Sistema de coordenadas fixo 1000x620 independente do tamanho renderizado.

Estrutura (não renomear, não remover):

- Pisos: `.floor`, `.floor.alt`; comodos **SALA** (`x=40 y=40 w=560 h=520`, label `SALA` x=80 y=540) e **QUARTO** (`x=600 y=40 w=360 h=520`, label `QUARTO` x=640 y=540); divisória `x=600`, vão de porta `x=600 y=320..400`, porta sala `y=560 x=280..360`; `.room-label`.
- Móveis `.furniture`, paredes `.wall`, `#lampGlow`.
- Dispositivo Luz da Sala: `g.device[data-device="living_room_light"]`, `tabindex=0`, `role=button`, `aria-label="Luz da Sala"`, `aria-pressed`; `.glow`, `.cable`, `.bulb`, `.bulb-core`, `.device-label`.
- Dispositivo Luz do Quarto: `g.device[data-device="bedroom_light"]`, `aria-label="Luz do Quarto"`.
- Dispositivo Ar-Condicionado da Sala: `g.device[data-device="living_room_ac"]`, `aria-label="Ar-Condicionado da Sala"`; `.ac-body`, `.ac-vent`, `.ac-led`, `.device-label`; `data-device="living_room_ac"`.
- Painel sensor: `g.sensor-panel` (ver abaixo).
- Painel setpoint: `g.ac-panel` (ver abaixo).
- Cabeçalho fora do SVG: `#status`, `#status-text`, classe `.online`, `.dot`; `id="status"` `role="status"`.

Estado visual vem de `render()` no `app.js`: `element.classList.toggle("on", on)`, `aria-pressed`, `#temperature-value`, `#temperature-bar`, `#ac-target-value`, `disabled` em `#ac-target-minus`/`#ac-target-plus`. Nomes de id/classe/`data-device` são contrato; estilos em `style.css` dependem deles (`.device.on .bulb`, `.device.on .ac-body`, `.device.on .ac-led`, `.temp.cold/.warm/.hot`, `.bar.cold/.hot`, `.ac-step:disabled`, `.sensor-panel .panel`, `.ac-panel .panel`, `.ac-panel .ac-target`, `.ac-panel-title`, `.ac-panel .ac-step`, `.sensor-panel .panel,.ac-panel .panel { stroke-width:4 }`).

## Contratos ids/WS (preservar)

### ids e classes a preservar

- Dispositivos: `data-device="living_room_light"`, `data-device="bedroom_light"`, `data-device="living_room_ac"`; `.device`; `data-device` espelha `Device` serde snake_case e `HouseState`.
- Sensor: `.sensor-panel`; título `SENSOR SALA` (`.panel-title`); `#temperature-value`; `.temp`; `.temp-unit`; `#temperature-bar`; `.bar`; `.bar-bg`.
- Setpoint: `.ac-panel`; título `ALVO` (`.ac-panel-title`, `.panel-title`); `#ac-target-value`; `#ac-target-minus`; `#ac-target-plus`; `.ac-step`; `.ac-target-minus`; `.ac-target-plus`; `foreignObject` XHTML com `xmlns="http://www.w3.org/1999/xhtml"`.
- Painel setpoint `aria-label="Ar-condicionado, temperatura alvo"`; botões `aria-label="Diminuir temperatura alvo"` / `aria-label="Aumentar temperatura alvo"`.
- Nomes de funções do contrato mencionados no projeto: `toggle`, `set_ac_target`, `stopPropagation`. `toggle(device)` envia `{"type":"toggle","device":...}`; `adjustAcTarget` envia `set_ac_target`; botões `+`/`-` não acionam `toggle`.

### WebSocket

Conexão `new WebSocket("ws://" + location.host + "/ws")`; reconexão em `close` com `setTimeout(connect, Math.min(500 * 2 ** attempts, 5000))`, reset `attempts` em `open`; `error` fecha o socket; `#status` `.online` + texto `conectado` / `reconectando…`. Sem auth.

Servidor -> cliente (única mensagem):

```json
{"type":"state","state":{
  "living_room_light":false,
  "bedroom_light":false,
  "living_room_ac":false,
  "living_room_temperature":25.0,
  "living_room_ac_target":24.0,
  "ac_target_temperature":24.0
},"origin":"..."}
```

`origin` informativo (`"conexao"`, `"planta baixa"`, `"home assistant"`, `"sensor"`, `"ressincronizacao"`); o frontend só faz `Object.assign(state, message.state); render();`. `message.type === "state"`. `origin` não é usado para lógica. `ac_target_temperature` espelha `living_room_ac_target`; contrato usa `living_room_ac_target`. Estado local inicial `living_room_ac_target: 22.0` (`DEFAULT_AC_TARGET`) e `living_room_temperature: 25.0`, sobrescrito pelo snapshot do servidor (`HouseState` padrão alvo 24.0; HTML inicial `22.0°C`, sobrescrito por `renderAcTarget`).

Cliente -> servidor (JSON `serde` tagged `type`, snake_case; `send` só se `socket.readyState === WebSocket.OPEN`; inválido é `warn` no servidor e ignorado):

- `{"type":"toggle","device":"living_room_light" | "bedroom_light" | "living_room_ac"}` -> `ClientMessage::Toggle`. Servidor inverte `!current`. `toggle` liga/desliga; mudar alvo nunca chama `toggle`.
- `{"type":"temperature","value":n}` -> `ClientMessage::Temperature`. Física envia cada nova leitura; `value` finito; servidor clampa 5..45, 1 decimal, publica `casa/sala/temperatura/state`. Origin `"sensor"`.
- `{"type":"set_ac_target","value":n}` -> `ClientMessage::SetAcTarget`. Setpoint 18..30 passo 0.5; servidor re-clampa/arredonda; inválido/repetido ignorado; nunca desliga o ar; origin `"planta baixa"`.

**`set_ac_target` vs `toggle`**: `set_ac_target` só ajusta `living_room_ac_target`; `toggle` com `living_room_ac` só ajusta `living_room_ac`. `adjustAcTarget(delta)` faz `event.preventDefault(); event.stopPropagation();`, `clampTarget(roundHalf(current + delta))`, `AC_TARGET_STEP=0.5`, não aciona o ar; `keydown` também `stopPropagation` (Enter/Espaço no botão não vira `toggle` nem borbulha). Botões `disabled` em 18/30. `set_ac_target` no servidor não altera `living_room_ac`.

**`stopPropagation`**: botões `+`/`-` estão dentro de `g.device[data-device="living_room_ac"]`? Na estrutura atual o `.ac-panel` é irmão de `.device`, mas a proteção permanece: `click` `preventDefault` + `stopPropagation`, `keydown` `stopPropagation`, para não propagar para `.device`/`[data-device]` nem disparar `toggle`. `.device-label` `pointer-events:none`; `.glow` `pointer-events:none`; `.ac-vent` `pointer-events:none`. Acessibilidade `.device` `tabindex=0` `role=button`, Enter/Espaço `preventDefault` + `toggle`. Não remover `stopPropagation` ao mover painéis.

**Sem quebrar MQTT**: contratos WS são exatamente os serde; não inventar `type`; não renomear `device`; não renomear `value`; não enviar `value` string; não mudar `living_room_ac_target`; não adicionar campos que o servidor ignore? (servidor ignora extras serde por padrão, mas contrato é só os acima); não mover painéis alterando ids/classes; não converter botões em elementos fora de `foreignObject` sem `xmlns`; não falar MQTT no frontend; não assumir `origin`. MQTT é só no Rust; frontend apenas `toggle`/`temperature`/`set_ac_target`.

## Painéis

### `.sensor-panel` SENSOR SALA

`g.sensor-panel` `transform="translate(430 390)"`; coords locais `0 0 150 150`; `.panel` `fill #1b1b1b stroke var(--border) stroke-width 5` (`.sensor-panel .panel,.ac-panel .panel { stroke-width:4 }`); título `SENSOR SALA` `.panel-title` `text-anchor=middle` x=75 y=26; `#temperature-value` `.temp.warm` x=75 y=96 `25.0` (`toFixed(1)`); `.temp-unit` `°C`; barra `.bar-bg` `x=10 y=134 w=130 h=8` + `#temperature-bar.bar` `width` `0..130`, `x=10 y=134 h=8`, `rx=0`; sem `rx` no painel (`rx=0`). Temperatura `cold` <24, `warm` 24..28, `hot` >28; barra `cold` <24 `hot` >28; `bar.width = clamp01((temperature-16)/(34-16)) * 130` `toFixed(1)`. Este painel é só leitura: não envia nada por si; valor vem de `state.living_room_temperature` e da física.

### `.ac-panel` ALVO +/- 0.5 18-30

`g.ac-panel` `transform="translate(52 52)"`; `aria-label="Ar-condicionado, temperatura alvo"`; coords locais `0 0 88 84`; `.panel`; título `ALVO` x=44 y=15 `text-anchor=middle` `.ac-panel-title`; `#ac-target-value` `.ac-target` `text-anchor=middle` `22.0°C` inicial, renderiza `target.toFixed(1)°C`; botões em `foreignObject` `x=8 y=52 w=30 h=26` (`#ac-target-minus.ac-step.ac-target-minus` `-`, `aria-label="Diminuir temperatura alvo"`) e `x=50 y=52 w=30 h=26` (`#ac-target-plus.ac-step.ac-target-plus` `+`, `aria-label="Aumentar temperatura alvo"`), `xmlns="http://www.w3.org/1999/xhtml"`, `style="width:100%;height:100%"`, `button type="button"`. **+/- 0.5** (`AC_TARGET_STEP=0.5`); **18-30** (`AC_TARGET_MIN=18`, `AC_TARGET_MAX=30`, `clampTarget`); `roundHalf` `Math.round(v*2)/2`; `roundHalf` + `clampTarget`; `disabled` `target <= 18+1e-9` / `>= 30-1e-9`; `clampTarget` não finito -> `DEFAULT_AC_TARGET=22.0`. `min_temp 18 max_temp 30 temp_step 0.5` no MQTT discovery casa com o painel. Painel separado da temperatura atual `SENSOR SALA`; não exibe modo `off`/`cool`; mover painel não muda MQTT.

## Física da temperatura (simulada no navegador)

Constantes em `app.js`, não no Rust. Comentário: laço da física; temperatura caminha em direção ao alvo (setpoint do ar ligado ou ambiente); cada leitura vai para o Rust que publica no MQTT; nunca ultrapassa o alvo (não gela além do setpoint).

- `AMBIENT_TEMPERATURE = 30.0`: sem ar-condicionado, sala esquenta até 30 °C.
- `AC_TARGET_MIN = 18.0`, `AC_TARGET_MAX = 30.0`, `AC_TARGET_STEP = 0.5`, `DEFAULT_AC_TARGET = 22.0` (setpoint inicial até servidor informar; servidor envia 24.0).
- `STEP = 0.35`: °C por tique.
- `TICK_MS = 2000`: intervalo entre leituras do sensor (`setInterval`, 2 s).
- `target = state.living_room_ac ? clampTarget(state.living_room_ac_target) : AMBIENT_TEMPERATURE`.
- `current = state.living_room_temperature`; `difference = target - current`; se `Math.abs(difference) < 0.05` retorna (sem envio).
- `next = current + Math.sign(difference) * Math.min(STEP, Math.abs(difference))`; `next = Math.round(next * 10) / 10`; `next = difference > 0 ? Math.min(next, target) : Math.max(next, target)`.
- **ar cool**: `living_room_ac` ligado resfria em direção ao setpoint; **para no setpoint**, sem overshoot; `Math.min/max` não ultrapassa; **nunca gela abaixo de 18**: setpoint mínimo 18 e para ao atingir setpoint; `AC_TARGET_MIN=18`; modo `cool` no servidor não força resfriamento além; mudar `living_room_ac_target` não liga o ar; ar `off` esquenta para 30.
- `render()` a cada tique; `send({"type":"temperature","value":next})`; servidor `App.temperature` publica `casa/sala/temperatura/state`. Sensor simulado no navegador; sem hardware. Física continua rodando mesmo sem WS aberta; `send` silencioso se socket não `OPEN`. `render()` inicial + `connect()` no load.

## Como mover painéis por `translate`, sem quebrar MQTT

Os painéis são `<g>` com coordenadas locais e `transform="translate(x y)"`; mover = **só editar `transform`** no `<g>`, preservando ids/classes e sem tocar `app.js`, `src/`, contratos WS ou MQTT.

- `.sensor-panel`: `transform="translate(430 390)"`; filhos usam `x/y` locais (`0 0 150 150`, `x=75`, `x=10`, `y=134`, `#temperature-value`, `#temperature-bar`, `#temperature-value` width etc). `render()` só usa `document.querySelector("#temperature-value")`, `#temperature-bar`, `classList`, `setAttribute("width", ...)`, `textContent`; não lê `transform`, `x`, `y`, `cx`, `cy`, `getBBox`, coordenadas de mouse, `getBoundingClientRect`. Mover `translate` não afeta JS.
- `.ac-panel`: `transform="translate(52 52)"`; filhos locais (`0 0 88 84`, `x=44`, `x=8`, `x=50`, `foreignObject`); `renderAcTarget` só `$("#ac-target-value").textContent`, `disabled`. `event.stopPropagation()` protege `toggle`. `foreignObject` move junto com `<g>`. `xmlns` XHTML preservado.
- Regras: não renomear `.sensor-panel`/`.ac-panel`; não remover `#temperature-value`, `#temperature-bar`, `#ac-target-value`, `#ac-target-minus`, `#ac-target-plus`; não remover `SENSOR SALA`/`ALVO`; não trocar `data-device`; não mover botões para fora do painel removendo `stopPropagation`; não alterar `viewBox 0 0 1000 620` sem ajustar tudo; não converter `.ac-step` sem `xmlns="http://www.w3.org/1999/xhtml"`; não usar CSS `transform` no `<g>` conflitando com atributo `transform` sem pretender; manter `pointer-events:none` onde já há; não enviar nada novo por WS por causa de posição. MQTT não muda: painel é só visual; `set_ac_target`/`toggle`/`temperature` intactos.
- Estilo CSS já `.sensor-panel .panel,.ac-panel .panel { stroke-width:4 }`, `.ac-panel .ac-target { font-size:22px; font-variant-numeric:tabular-nums }`, `.ac-panel .ac-panel-title { font-size:11px }`, `.ac-panel .ac-step { font-size:18px }`, `.ac-panel .ac-target { font-size:30px... }` overridden, `.sensor-panel` sem regra própria além de `.panel`. Mover `translate` independe de CSS.

## Frontend sem MQTT, sem Node, sem CDN

Frontend não importa rumqttc, não abre `1883`, não usa `mosquitto`, não usa Home Assistant API, não usa `fetch` para estado (só WS `/ws`), não usa `EventSource`, não precisa Node para rodar, sem `package.json`, sem `node_modules`, sem CDN, sem `import`, sem módulos ES externos; `app.js` clássico `<script src="/app.js">`; CSS local `/style.css`; `#lampGlow` local; `Fira Code` local fallback `ui-monospace`, `Cascadia Mono`, `monospace`, sem `@font-face` remoto. Servir ao vivo F5 só funciona com `cargo run` e `static/` no lugar; `node --check` opcional só para sintaxe. Não quebrar MQTT: manter contratos, não renomear ids, não inventar `type`, não falar direto com broker.

## Checks frontend

- `node --check static/app.js` (sintaxe; Node não exigido em runtime).
- `cargo test` (contratos serde `set_ac_target`, clamp, etc).
- F5 com `cargo run`, sem `cargo build` para `static/`.
- sem travessão em docs/comentários; não usar travessão; código em inglês, comentários PT-BR.

Ver [Arquitetura](arquitetura.md), [Desenvolvimento](desenvolvimento.md), [Índice](README.md).
