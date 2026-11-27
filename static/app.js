// Planta baixa do navegador: simula o comportamento físico dos eletrônicos e
// conversa com o Rust por WebSocket. Não conhece MQTT nem o Home Assistant.

// Constantes da simulação física da sala.
const AMBIENT_TEMPERATURE = 30.0; // sem ar-condicionado, a sala esquenta até aqui
const AC_TARGET_MIN = 18.0; // setpoint mínimo do ar-condicionado
const AC_TARGET_MAX = 30.0; // setpoint máximo do ar-condicionado
const AC_TARGET_STEP = 0.5; // passo dos botões +/− do setpoint
const DEFAULT_AC_TARGET = 22.0; // setpoint inicial até o servidor informar
const STEP = 0.35; // °C por tique
const TICK_MS = 2000; // intervalo entre leituras do sensor

const state = {
  living_room_light: false,
  bedroom_light: false,
  living_room_ac: false,
  living_room_temperature: 25.0,
  living_room_ac_target: DEFAULT_AC_TARGET,
};

let socket = null;
let attempts = 0;

const $ = (selector) => document.querySelector(selector);

function connect() {
  socket = new WebSocket(`ws://${location.host}/ws`);

  socket.addEventListener("open", () => {
    attempts = 0;
    setStatus(true, "conectado");
  });

  socket.addEventListener("close", () => {
    setStatus(false, "reconectando…");
    const delay = Math.min(500 * 2 ** attempts, 5000);
    attempts += 1;
    setTimeout(connect, delay);
  });

  socket.addEventListener("error", () => socket.close());

  socket.addEventListener("message", (event) => {
    const message = JSON.parse(event.data);
    if (message.type === "state") {
      Object.assign(state, message.state);
      render();
    }
  });
}

function send(payload) {
  if (socket && socket.readyState === WebSocket.OPEN) {
    socket.send(JSON.stringify(payload));
  }
}

// Aciona um dispositivo: o Rust aplica, publica no MQTT e devolve o estado.
function toggle(device) {
  send({ type: "toggle", device });
}

function render() {
  for (const id of ["living_room_light", "bedroom_light", "living_room_ac"]) {
    const element = document.querySelector(`[data-device="${id}"]`);
    if (!element) continue;
    const on = Boolean(state[id]);
    element.classList.toggle("on", on);
    element.setAttribute("aria-pressed", String(on));
  }

  const temperature = state.living_room_temperature;
  const value = $("#temperature-value");
  value.textContent = temperature.toFixed(1);
  value.classList.toggle("cold", temperature < 24);
  value.classList.toggle("warm", temperature >= 24 && temperature <= 28);
  value.classList.toggle("hot", temperature > 28);

  const bar = $("#temperature-bar");
  const ratio = Math.max(0, Math.min(1, (temperature - 16) / (34 - 16)));
  bar.setAttribute("width", (ratio * 130).toFixed(1));
  bar.classList.toggle("cold", temperature < 24);
  bar.classList.toggle("hot", temperature > 28);

  renderAcTarget();
}

// Setpoint do ar-condicionado (separado da temperatura atual do sensor).
function renderAcTarget() {
  const target = clampTarget(state.living_room_ac_target);
  const value = $("#ac-target-value");
  if (value) value.textContent = `${target.toFixed(1)}°C`;

  const minus = $("#ac-target-minus");
  const plus = $("#ac-target-plus");
  if (minus) minus.disabled = target <= AC_TARGET_MIN + 1e-9;
  if (plus) plus.disabled = target >= AC_TARGET_MAX - 1e-9;
}

function clampTarget(value) {
  const number = Number(value);
  if (!Number.isFinite(number)) return DEFAULT_AC_TARGET;
  return Math.min(AC_TARGET_MAX, Math.max(AC_TARGET_MIN, number));
}

function roundHalf(value) {
  return Math.round(value * 2) / 2;
}

// Ajusta o setpoint em passos de 0.5, clampa 18..30, avisa o Rust.
// Não aciona o toggle do ar-condicionado.
function adjustAcTarget(delta) {
  const current = clampTarget(state.living_room_ac_target);
  const next = clampTarget(roundHalf(current + delta));
  if (next === current) {
    renderAcTarget();
    return;
  }
  state.living_room_ac_target = next;
  renderAcTarget();
  send({ type: "set_ac_target", value: next });
}

function bindAcTargetButton(selector, delta) {
  const button = $(selector);
  if (!button) return;
  button.addEventListener("click", (event) => {
    event.preventDefault();
    event.stopPropagation();
    adjustAcTarget(delta);
  });
  // Não deixa Enter/Espaço no botão virarem toggle do ar nem borbulharem.
  button.addEventListener("keydown", (event) => event.stopPropagation());
}

function setStatus(online, text) {
  $("#status").classList.toggle("online", online);
  $("#status-text").textContent = text;
}

document.querySelectorAll("[data-device]").forEach((element) => {
  const device = element.dataset.device;
  element.addEventListener("click", () => toggle(device));
  element.addEventListener("keydown", (event) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      toggle(device);
    }
  });
});

// Botões +/− do setpoint do ar-condicionado: não acionam o toggle do ar.
bindAcTargetButton("#ac-target-minus", -AC_TARGET_STEP);
bindAcTargetButton("#ac-target-plus", AC_TARGET_STEP);

// Laço da física: a temperatura caminha em direção ao alvo (setpoint do ar
// ligado ou ambiente) e cada leitura vai para o Rust, que publica no MQTT.
setInterval(() => {
  const target = state.living_room_ac ? clampTarget(state.living_room_ac_target) : AMBIENT_TEMPERATURE;
  const current = state.living_room_temperature;
  const difference = target - current;
  if (Math.abs(difference) < 0.05) return;

  let next = current + Math.sign(difference) * Math.min(STEP, Math.abs(difference));
  next = Math.round(next * 10) / 10;
  // nunca ultrapassa o alvo (não gela além do setpoint)
  next = difference > 0 ? Math.min(next, target) : Math.max(next, target);

  state.living_room_temperature = next;
  render();
  send({ type: "temperature", value: next });
}, TICK_MS);

render();
connect();
