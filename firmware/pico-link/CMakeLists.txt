# LLM Boy Advance link adapter firmware for the Raspberry Pi Pico (RP2040).
# Build: scripts/build-pico.sh (Pico SDK in Docker) -> firmware/pico-link/build/lba-pico-link.uf2
cmake_minimum_required(VERSION 3.13)

include($ENV{PICO_SDK_PATH}/external/pico_sdk_import.cmake)

project(lba_pico_link C CXX ASM)
set(CMAKE_C_STANDARD 11)
pico_sdk_init()

add_executable(lba-pico-link src/main.c src/link_core.c src/usb_descriptors.c)
pico_generate_pio_header(lba-pico-link ${CMAKE_CURRENT_LIST_DIR}/src/gba_spi.pio)
target_include_directories(lba-pico-link PRIVATE ${CMAKE_CURRENT_LIST_DIR}/src)
target_compile_options(lba-pico-link PRIVATE -Wall -Wextra -Werror)
target_link_libraries(lba-pico-link PRIVATE pico_stdlib pico_unique_id hardware_pio tinyusb_device)
pico_add_extra_outputs(lba-pico-link)
