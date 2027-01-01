FROM node:24.24.0-bookworm-slim
COPY site /site
COPY static.mjs /
USER node
EXPOSE 8080
CMD ["node", "/static.mjs"]
