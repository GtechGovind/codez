# The tools for scripts/linux-app.sh. Ubuntu 22.04, so that the app also runs on systems of 2022.
# It always builds for x86_64, also on a Mac or another ARM computer.
FROM ubuntu:22.04
RUN if [ "$(dpkg --print-architecture)" != amd64 ]; then \
        dpkg --add-architecture amd64; \
        sed -i 's/^deb http/deb [arch=arm64] http/' /etc/apt/sources.list; \
        for part in jammy jammy-updates jammy-security; do \
            echo "deb [arch=amd64] http://archive.ubuntu.com/ubuntu $part main universe" >> /etc/apt/sources.list; \
        done; \
        other="gcc-x86-64-linux-gnu g++-x86-64-linux-gnu libstdc++6:amd64"; \
    fi \
    && apt-get update && apt-get install -y --no-install-recommends $other \
        ca-certificates curl build-essential cmake pkg-config clang lld git \
        libxkbcommon-x11-dev:amd64 libwayland-dev:amd64 libfontconfig-dev:amd64 libxcb1-dev:amd64 \
        libx11-xcb-dev:amd64 libssl-dev:amd64
RUN ln -s /usr/bin/ld.lld /usr/local/bin/x86_64-linux-gnu-ld.lld
RUN curl -sSf https://sh.rustup.rs | RUSTUP_HOME=/rust CARGO_HOME=/rust sh -s -- -y --profile minimal \
    --default-toolchain 1.100.1 --component clippy --component rustfmt --target x86_64-unknown-linux-gnu
ENV RUSTUP_HOME=/rust PATH=/rust/bin:$PATH CARGO_PROFILE_DEV_DEBUG=false \
    CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu \
    CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc \
    CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS="-C link-arg=-fuse-ld=lld" \
    PKG_CONFIG_ALLOW_CROSS=1 PKG_CONFIG_LIBDIR=/usr/lib/x86_64-linux-gnu/pkgconfig:/usr/share/pkgconfig
