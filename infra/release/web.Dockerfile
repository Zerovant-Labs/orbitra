FROM docker.io/library/node:22.22.0-bookworm-slim@sha256:dd9d21971ec4395903fa6143c2b9267d048ae01ca6d3ea96f16cb30df6187d94
WORKDIR /app
ENV NEXT_TELEMETRY_DISABLED=1
RUN corepack enable && chown node:node /app
COPY --chown=node:node . .
USER node
RUN pnpm install --frozen-lockfile && pnpm --filter @orbitra/web build
CMD ["pnpm", "--filter", "@orbitra/web", "start"]
