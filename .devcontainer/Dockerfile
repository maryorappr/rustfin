FROM mcr.microsoft.com/devcontainers/rust:1-bookworm

# VS Code writes server files before onCreateCommand can fix volume ownership.
RUN install -d -o vscode -g vscode /home/vscode/.vscode-server /home/vscode/.vscode-server/extensions

RUN apt-get update && apt-get install -y --no-install-recommends \
    libx11-6 libx11-xcb1 libxcursor1 libxi6 libxkbcommon-x11-0 libxrandr2 \
    libmpv2 zenity \
    && rm -rf /var/lib/apt/lists/*
