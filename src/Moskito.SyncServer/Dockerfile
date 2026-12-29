# Moskito.SyncServer — image Docker multi-stage.
# Construction : docker build -t moskito-sync src/Moskito.SyncServer
#                (ou ./packaging/docker/build.sh depuis la racine du dépôt)
# Exécution    : docker run -d -p 5210:5210 -e MOSKITO_SYNC_TOKEN=<jeton> \
#                    -v moskito-sync-data:/data moskito-sync

# ----- Construction : SDK complet -----
FROM mcr.microsoft.com/dotnet/sdk:10.0 AS build
WORKDIR /src

# Restauration mise en cache : le projet d'abord, les sources ensuite.
COPY Moskito.SyncServer.csproj ./
RUN dotnet restore Moskito.SyncServer.csproj

COPY . .
RUN dotnet publish Moskito.SyncServer.csproj -c Release --no-restore -o /app \
    /p:UseAppHost=false

# ----- Exécution : image minimale ASP.NET (Alpine), non-root -----
FROM mcr.microsoft.com/dotnet/aspnet:10.0-alpine AS final

# Utilisateur non privilégié : le serveur ne tourne jamais en root.
RUN adduser -D -H -u 10001 moskito \
    && mkdir -p /data \
    && chown moskito:moskito /data

WORKDIR /app
COPY --from=build --chown=moskito:moskito /app ./

# Blobs dans le volume /data ; écoute HTTP sur toutes les interfaces du
# conteneur (publié sur 5210 — HTTPS via reverse proxy, voir le README).
# Le jeton Bearer est fourni à l'exécution : MOSKITO_SYNC_TOKEN.
ENV MOSKITO_SYNC_DATA=/data \
    ASPNETCORE_URLS=http://0.0.0.0:5210
VOLUME ["/data"]
EXPOSE 5210

HEALTHCHECK --interval=30s --timeout=5s --retries=3 \
    CMD wget -qO- http://127.0.0.1:5210/health || exit 1

USER moskito
ENTRYPOINT ["dotnet", "Moskito.SyncServer.dll"]
