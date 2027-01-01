FROM node:24.24.0-bookworm-slim AS web
WORKDIR /src
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml .npmrc ./
COPY game/client/package.json game/client/
COPY server/panel/package.json server/panel/
RUN corepack enable && pnpm install --frozen-lockfile --filter craftverse --filter @craftverse/panel...
COPY server/panel server/panel
COPY shared/cvpack shared/cvpack
COPY mod_sdk/schemas/manifest.cv.schema.json mod_sdk/schemas/
RUN pnpm build:panel
COPY game/client/library.ts game/client/
COPY game/content game/content
COPY server/resources.json server/
COPY scripts/server-library.mjs scripts/
RUN node --input-type=module -e "import {serverLibrary} from './scripts/server-library.mjs'; process.stdout.write(serverLibrary())" > /src/library.json

FROM rust:1.101.0-bookworm AS native
WORKDIR /src
COPY Cargo.toml Cargo.lock LICENSE ./
COPY game/engine game/engine
COPY game/content game/content
COPY scripts/wasm-bindings scripts/wasm-bindings
COPY server server
COPY --from=web /src/server/panel/dist server/panel/dist
ARG CV_VERSION
ARG GITHUB_SHA
RUN cargo build -p craftverse-server --locked --release

FROM debian:bookworm-slim
RUN mkdir /data && chown 10001:10001 /data
COPY --from=native /src/target/release/craftverse-server /usr/local/bin/
COPY --from=web /src/library.json /opt/craftverse/library.json
USER 10001:10001
ENV CV_WORLD_DIR=/data CV_BIND=0.0.0.0 CV_PANEL_BIND=0.0.0.0 CV_PANEL_PORT=8081
EXPOSE 8081/tcp 25565/udp
ENTRYPOINT ["sh","-c","exec craftverse-server --serve 25565 < /opt/craftverse/library.json"]
