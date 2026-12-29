FROM scratch
COPY craftverse-server /craftverse-server
ENTRYPOINT ["/craftverse-server"]
CMD ["--probe", "/data"]
