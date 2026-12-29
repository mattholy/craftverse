FROM node:22
COPY site /site
COPY static.mjs /
USER node
EXPOSE 8080
CMD ["node", "/static.mjs"]
