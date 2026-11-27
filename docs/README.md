# Documentação, Casa Inteligente

Índice da documentação do simulador **Casa Inteligente (Simulador MQTT)**: Rust (axum + rumqttc + tokio + serde + tracing), planta baixa em HTML/SVG, WebSocket `/ws`, broker Mosquitto local e Home Assistant opcional. Tudo offline: sem Node, sem CDN, sem cloud.

- [Arquitetura](arquitetura.md): componentes, offline, fluxo de dados MQTT/WebSocket, estado `HouseState`, MQTT Discovery, decisões de design.
- [Frontend](frontend.md): planta baixa SVG (`viewBox 0 0 1000 620`, SALA/QUARTO), servir ao vivo com F5 sem `cargo build`, contratos de ids e WebSocket, painéis `SENSOR SALA` e `ALVO`, física da temperatura, como mover painéis com `translate` sem quebrar MQTT.
- [Desenvolvimento](desenvolvimento.md): pré-requisitos, comandos, testes, build, docker compose, SELinux, estrutura de pastas, troubleshooting, checks (`node --check`, `cargo test`, sem travessão, não commitar `.storage`).

Visão geral em [README.md](../README.md). Nada fora de `docs/` é alterado por esta documentação; nenhum arquivo é commitado.
