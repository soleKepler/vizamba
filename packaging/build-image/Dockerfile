# Builds the Linux program: Ubuntu 22.04, so it starts on every system with glibc 2.35 or newer.
FROM ubuntu:22.04
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends ca-certificates curl git file pkg-config build-essential cmake nasm clang libasound2-dev libxkbcommon-dev libwayland-dev libdbus-1-dev
ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:$PATH
RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain 1.100.1 && chmod -R a+rwX /opt/cargo /opt/rustup
