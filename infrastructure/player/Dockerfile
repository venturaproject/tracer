FROM node:22-alpine

ENV NODE_ENV=production
WORKDIR /app

COPY player/package.json ./package.json
COPY player/src ./src
COPY player/public ./public

RUN mkdir -p /var/lib/tracer-player/cache \
    && chown -R node:node /app /var/lib/tracer-player

USER node
ENV TRACER_PLAYER_BIND=0.0.0.0
ENV TRACER_PLAYER_PORT=8170
ENV TRACER_PLAYER_CACHE=/var/lib/tracer-player/cache
ENV TRACER_CENTRAL_URL=http://api:8000

EXPOSE 8170
CMD ["node", "src/server.js"]
