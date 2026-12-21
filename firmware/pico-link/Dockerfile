# Build environment for the link adapter firmware: Pico SDK + ARM GCC + pioasm + picotool.
# Used by scripts/build-pico.sh and the release workflow. Versions are pinned.
FROM ubuntu:24.04

RUN apt-get update && apt-get install -y --no-install-recommends \
        build-essential cmake git python3 ca-certificates pkg-config libusb-1.0-0-dev \
        gcc-arm-none-eabi libnewlib-arm-none-eabi libstdc++-arm-none-eabi-newlib \
    && rm -rf /var/lib/apt/lists/*

ARG PICO_SDK_VERSION=2.1.1
ARG PICOTOOL_VERSION=2.1.1
RUN git clone --depth 1 -b ${PICO_SDK_VERSION} https://github.com/raspberrypi/pico-sdk /opt/pico-sdk \
    && git -C /opt/pico-sdk submodule update --init --depth 1 lib/tinyusb
ENV PICO_SDK_PATH=/opt/pico-sdk

# pioasm on its own: the host tests run the assembled program in a PIO interpreter.
RUN cmake -S /opt/pico-sdk/tools/pioasm -B /opt/build/pioasm \
    && cmake --build /opt/build/pioasm -j \
    && cp /opt/build/pioasm/pioasm /usr/local/bin/

# picotool makes the .uf2; installed here so the SDK does not fetch it on every build.
RUN git clone --depth 1 -b ${PICOTOOL_VERSION} https://github.com/raspberrypi/picotool /opt/picotool-src \
    && cmake -S /opt/picotool-src -B /opt/build/picotool -DCMAKE_INSTALL_PREFIX=/opt/picotool -DPICOTOOL_FLAT_INSTALL=1 \
    && cmake --build /opt/build/picotool -j \
    && cmake --install /opt/build/picotool
ENV picotool_DIR=/opt/picotool/picotool
