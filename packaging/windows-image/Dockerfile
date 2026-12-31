# Builds the Windows program with MinGW and its installer with Inno Setup under Wine.
FROM debian:trixie
RUN dpkg --add-architecture i386 && apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends ca-certificates curl git build-essential cmake nasm clang wine wine32 wine64 xvfb xauth procps mesa-vulkan-drivers libgl1-mesa-dri gcc-mingw-w64-x86-64-posix g++-mingw-w64-x86-64-posix
ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:$PATH
RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain 1.100.1 -t x86_64-pc-windows-gnu && chmod -R a+rwX /opt/cargo /opt/rustup
