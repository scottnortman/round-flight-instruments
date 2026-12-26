cmake_minimum_required(VERSION 3.21)

set(WAVESHARE_DEMO_DIR "" CACHE PATH "Extracted RP2350-Touch-LCD-2.1 demo root")
set(PICO_SDK_PATH "" CACHE PATH "Pico SDK directory")
set(vendor_bsp "${WAVESHARE_DEMO_DIR}/libraries/bsp")
if(NOT EXISTS "${vendor_bsp}/bsp_st7701.c" OR NOT EXISTS "${vendor_bsp}/pio_rgb.pio")
    message(FATAL_ERROR "Set WAVESHARE_DEMO_DIR to the extracted RP2350-Touch-LCD-2.1 archive root")
endif()
if(NOT EXISTS "${PICO_SDK_PATH}/pico_sdk_init.cmake")
    message(FATAL_ERROR "Set PICO_SDK_PATH to the Pico SDK directory")
endif()

set(PICO_BOARD waveshare_rp2350_touch_lcd_2.1 CACHE STRING "Pico SDK board")
if(NOT PICO_BOARD STREQUAL "waveshare_rp2350_touch_lcd_2.1")
    message(FATAL_ERROR "This probe requires PICO_BOARD=waveshare_rp2350_touch_lcd_2.1")
endif()
set(PICO_BOARD_HEADER_DIRS "${WAVESHARE_DEMO_DIR}/boards")
include("${PICO_SDK_PATH}/pico_sdk_init.cmake")
project(rp2350_render_probe C CXX ASM)
pico_sdk_init()

find_program(CARGO cargo REQUIRED)
set(rust_target thumbv8m.main-none-eabi)
set(rust_dir "${CMAKE_CURRENT_BINARY_DIR}/rust")
set(rust_lib "${rust_dir}/${rust_target}/release/librp2350_render_probe.a")
add_custom_target(rust_render
    COMMAND "${CMAKE_COMMAND}" -E env "CARGO_TARGET_THUMBV8M_MAIN_NONE_EABI_RUSTFLAGS=-C target-cpu=cortex-m33"
        "${CARGO}" build --locked --release --target "${rust_target}" --target-dir "${rust_dir}"
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
    BYPRODUCTS "${rust_lib}"
    VERBATIM)

add_executable(rp2350_render_probe scanout.c "${vendor_bsp}/bsp_st7701.c")
add_dependencies(rp2350_render_probe rust_render)
target_compile_features(rp2350_render_probe PRIVATE c_std_11)
target_compile_definitions(rp2350_render_probe PRIVATE PICO_STACK_SIZE=0x1000
    PICO_CORE1_STACK_SIZE=0 PICO_STDIO_USB_STDOUT_TIMEOUT_US=1000)
target_include_directories(rp2350_render_probe PRIVATE "${vendor_bsp}")
target_link_libraries(rp2350_render_probe PRIVATE "${rust_lib}"
    pico_stdlib pico_multicore hardware_dma hardware_pio hardware_pwm)
pico_generate_pio_header(rp2350_render_probe "${vendor_bsp}/pio_rgb.pio")
pico_generate_pio_header(rp2350_render_probe "${CMAKE_CURRENT_SOURCE_DIR}/palette.pio")
pico_enable_stdio_usb(rp2350_render_probe 1)
pico_enable_stdio_uart(rp2350_render_probe 0)
pico_set_program_name(rp2350_render_probe "Round Flight Instruments RP2350 render probe")
pico_add_extra_outputs(rp2350_render_probe)
