#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>

#include "bsp_st7701.h"
#include "hardware/clocks.h"
#include "hardware/dma.h"
#include "hardware/pio.h"
#include "hardware/sync.h"
#include "palette.pio.h"
#include "pico/multicore.h"
#include "pio_rgb.pio.h"

#if !PICO_RP2350 || PICO_RP2350A
#error This probe targets the Waveshare RP2350-Touch-LCD-2.1 with RP2350B.
#endif

enum { WIDTH = 480, HEIGHT = 480, PIXELS = WIDTH * HEIGHT };
enum { COLORS = 256, NO_SLOT = 2, PIO_GPIO_BASE = 16 };
enum { FRAME_PERIOD_US = 33333, SCREEN_COUNT = 9, SCREEN_TIME_MS = 5000 };
enum { SCANOUT_BACKLOG = 1, SCANOUT_RGB_STALL = 2, SCANOUT_NO_VSYNC = 3 };

extern uint32_t rfi_render_probe_frame(uint8_t *indices, uint16_t *palette,
                                       uint32_t screen, uint32_t elapsed_ms);
// Use the vendor's board-specific 9-bit SPI initialization alone.
extern void bsp_st7701_spi_init(void);

static PIO const sync_pio = pio1;
static PIO const data_pio = pio2;
static uint rgb_sm, palette_sm, palette_offset;
static pio_sm_config palette_config;
static uint index_dma, address_dma, color_dma;

static _Alignas(4) uint8_t frames[2][PIXELS];
static _Alignas(1024) uint32_t scanout_palette[2][COLORS];
static _Alignas(8) uint32_t render_stack[12 * 1024 / sizeof(uint32_t)];
_Static_assert(sizeof(scanout_palette[0]) == 1024, "Palette base must be 1 KiB aligned");

// Core 1 renders only when pending_slot is free. The core 0 VSYNC handler
// updates front_slot before releasing the previous front buffer to core 1.
static atomic_uint front_slot;
static atomic_uint pending_slot = NO_SLOT;
static atomic_uint scanout_frames, presented_frames, scanout_fault;
static atomic_bool first_frame_ready, scanout_running;

void rfi_probe_panic(void) {
    panic("Rust render probe panic");
}

static void vsync_irq(uint gpio, uint32_t events) {
    if (gpio != BSP_LCD_VSYNC_PIN || !(events & GPIO_IRQ_EDGE_FALL)) {
        return;
    }
    bool stalled = data_pio->fdebug & (1u << (PIO_FDEBUG_TXSTALL_LSB + rgb_sm));
    bool has_backlog = dma_channel_is_busy(index_dma) || dma_channel_is_busy(color_dma) ||
        !pio_sm_is_rx_fifo_empty(data_pio, palette_sm) ||
        !pio_sm_is_tx_fifo_empty(data_pio, palette_sm) ||
        !pio_sm_is_tx_fifo_empty(data_pio, rgb_sm);
    if (atomic_load_explicit(&scanout_frames, memory_order_relaxed) && (stalled || has_backlog)) {
        // Incomplete scanout invalidates the frame boundary. Keep the buffers
        // owned by scanout, blank the backlight, and report a latched fault.
        gpio_put(BSP_LCD_BL_PIN, 0);
        atomic_store_explicit(&scanout_fault, stalled ? SCANOUT_RGB_STALL : SCANOUT_BACKLOG,
                              memory_order_release);
        gpio_set_irq_enabled(BSP_LCD_VSYNC_PIN, GPIO_IRQ_EDGE_FALL, false);
        return;
    }
    uint front = atomic_load_explicit(&front_slot, memory_order_relaxed);
    uint pending = atomic_load_explicit(&pending_slot, memory_order_acquire);
    if (pending != NO_SLOT) {
        front = pending;
        atomic_store_explicit(&front_slot, front, memory_order_relaxed);
        atomic_store_explicit(&pending_slot, NO_SLOT, memory_order_release);
        atomic_fetch_add_explicit(&presented_frames, 1, memory_order_relaxed);
    }

    // The old palette and pixel data have fully drained during blanking.
    // Restart the address generator with the newly latched palette base.
    pio_sm_init(data_pio, palette_sm, palette_offset, &palette_config);
    pio_sm_put(data_pio, palette_sm, (uintptr_t)scanout_palette[front] >> 10);
    pio_sm_set_enabled(data_pio, palette_sm, true);
    dma_channel_set_trans_count(index_dma, PIXELS / sizeof(uint32_t), false);
    dma_channel_set_read_addr(index_dma, frames[front], true);
    atomic_fetch_add_explicit(&scanout_frames, 1, memory_order_release);
}

static void setup_dma(void) {
    index_dma = dma_claim_unused_channel(true);
    address_dma = dma_claim_unused_channel(true);
    color_dma = dma_claim_unused_channel(true);

    dma_channel_config c = dma_channel_get_default_config(index_dma);
    channel_config_set_transfer_data_size(&c, DMA_SIZE_32);
    channel_config_set_read_increment(&c, true);
    channel_config_set_bswap(&c, true);  // The address SM consumes the high byte first.
    channel_config_set_high_priority(&c, true);
    channel_config_set_dreq(&c, pio_get_dreq(data_pio, palette_sm, true));
    dma_channel_configure(index_dma, &c, &data_pio->txf[palette_sm], NULL, 0, false);

    // Each word out of the address SM triggers a one-word SRAM read into the
    // display TX FIFO. Completion re-arms the address channel for the next byte.
    c = dma_channel_get_default_config(color_dma);
    channel_config_set_transfer_data_size(&c, DMA_SIZE_32);
    channel_config_set_read_increment(&c, false);
    channel_config_set_high_priority(&c, true);
    channel_config_set_dreq(&c, pio_get_dreq(data_pio, rgb_sm, true));
    channel_config_set_chain_to(&c, address_dma);
    dma_channel_configure(color_dma, &c, &data_pio->txf[rgb_sm], NULL, 1, false);

    c = dma_channel_get_default_config(address_dma);
    channel_config_set_transfer_data_size(&c, DMA_SIZE_32);
    channel_config_set_read_increment(&c, false);
    channel_config_set_high_priority(&c, true);
    channel_config_set_dreq(&c, pio_get_dreq(data_pio, palette_sm, false));
    dma_channel_configure(address_dma, &c, &dma_hw->ch[color_dma].al3_read_addr_trig,
                          &data_pio->rxf[palette_sm], 1, true);
}

static void connect_outputs(PIO pio, uint sm, uint base, uint count) {
    for (uint i = 0; i < count; ++i) {
        pio_gpio_init(pio, base + i);
    }
    pio_sm_set_consecutive_pindirs(pio, sm, base, count, true);
}

static void start_scanout(void) {
    bsp_st7701_spi_init();
    pio_set_gpio_base(sync_pio, PIO_GPIO_BASE);
    pio_set_gpio_base(data_pio, PIO_GPIO_BASE);
    uint hsync_sm = pio_claim_unused_sm(sync_pio, true);
    uint vsync_sm = pio_claim_unused_sm(sync_pio, true);
    uint de_sm = pio_claim_unused_sm(data_pio, true);
    rgb_sm = pio_claim_unused_sm(data_pio, true);
    palette_sm = pio_claim_unused_sm(data_pio, true);

    uint offset = pio_add_program(sync_pio, &hsync_program);
    pio_sm_config c = hsync_program_get_default_config(offset);
    sm_config_set_sideset_pins(&c, BSP_LCD_HSYNC_PIN);
    sm_config_set_clkdiv(&c, (float)clock_get_hz(clk_sys) / (2 * BSP_LCD_PCLK_FREQ));
    connect_outputs(sync_pio, hsync_sm, BSP_LCD_HSYNC_PIN, 2);
    pio_sm_init(sync_pio, hsync_sm, offset, &c);

    offset = pio_add_program(sync_pio, &vsync_program);
    c = vsync_program_get_default_config(offset);
    sm_config_set_sideset_pins(&c, BSP_LCD_VSYNC_PIN);
    connect_outputs(sync_pio, vsync_sm, BSP_LCD_VSYNC_PIN, 1);
    pio_sm_init(sync_pio, vsync_sm, offset, &c);

    offset = pio_add_program(data_pio, &rgb_de_program);
    c = rgb_de_program_get_default_config(offset);
    sm_config_set_sideset_pins(&c, BSP_LCD_DE_PIN);
    sm_config_set_in_pins(&c, PIO_GPIO_BASE);
    connect_outputs(data_pio, de_sm, BSP_LCD_DE_PIN, 1);
    pio_sm_init(data_pio, de_sm, offset, &c);

    offset = pio_add_program(data_pio, &rgb_program);
    c = rgb_program_get_default_config(offset);
    sm_config_set_out_pins(&c, BSP_LCD_DATA0_PIN, 16);
    sm_config_set_in_pins(&c, PIO_GPIO_BASE);
    sm_config_set_out_shift(&c, true, false, 32);
    sm_config_set_fifo_join(&c, PIO_FIFO_JOIN_TX);
    connect_outputs(data_pio, rgb_sm, BSP_LCD_DATA0_PIN, 16);
    pio_sm_init(data_pio, rgb_sm, offset, &c);

    palette_offset = pio_add_program(data_pio, &palette_address_program);
    palette_config = palette_address_program_get_default_config(palette_offset);
    sm_config_set_out_shift(&palette_config, false, true, 32);
    sm_config_set_in_shift(&palette_config, true, true, 30);
    pio_sm_init(data_pio, palette_sm, palette_offset, &palette_config);

    setup_dma();
    pio_sm_put(sync_pio, hsync_sm, WIDTH - 1);
    pio_sm_put(sync_pio, vsync_sm, HEIGHT - 1);
    pio_sm_put(data_pio, de_sm, HEIGHT - 1);
    pio_sm_put(data_pio, rgb_sm, WIDTH - 1);
    gpio_set_irq_enabled_with_callback(BSP_LCD_VSYNC_PIN, GPIO_IRQ_EDGE_FALL, true, vsync_irq);
    pio_enable_sm_mask_in_sync(data_pio, (1u << de_sm) | (1u << rgb_sm));
    pio_enable_sm_mask_in_sync(sync_pio, (1u << hsync_sm) | (1u << vsync_sm));
}

static uint render_slot(uint slot, uint32_t screen, uint32_t elapsed_ms) {
    uint16_t rgb565[COLORS] = {0};
    uint count = rfi_render_probe_frame(frames[slot], rgb565, screen, elapsed_ms);
    for (uint i = 0; i < count; ++i) {
        scanout_palette[slot][i] = rgb565[i];
    }
    return count;
}

static void render_loop(void) {
    if (!render_slot(0, 0, 0)) {
        panic("RGB test pattern render failed");
    }
    atomic_store_explicit(&first_frame_ready, true, memory_order_release);
    while (!atomic_load_explicit(&scanout_running, memory_order_acquire)) {
        tight_loop_contents();
    }

    uint64_t started = time_us_64();
    uint64_t report_at = started + 1000000;
    uint32_t max_render_us = 0, max_palette = 0, budget_misses = 0, palette_faults = 0;
    uint32_t last_scans = atomic_load_explicit(&scanout_frames, memory_order_relaxed);
    uint32_t last_presents = 0;
    while (true) {
        uint64_t begin = time_us_64();
        uint32_t elapsed_ms = (uint32_t)((begin - started) / 1000);
        uint32_t screen = (elapsed_ms / SCREEN_TIME_MS) % SCREEN_COUNT;

        if (atomic_load_explicit(&pending_slot, memory_order_acquire) == NO_SLOT &&
            !atomic_load_explicit(&scanout_fault, memory_order_acquire)) {
            uint slot = 1u - atomic_load_explicit(&front_slot, memory_order_relaxed);
            uint count = render_slot(slot, screen, elapsed_ms);
            uint32_t duration = (uint32_t)(time_us_64() - begin);
            if (duration > max_render_us) max_render_us = duration;
            if (count > max_palette) max_palette = count;
            if (duration > FRAME_PERIOD_US) budget_misses++;
            if (count) {
                atomic_store_explicit(&pending_slot, slot, memory_order_release);
            } else {
                palette_faults++;
            }
        }

        if (begin >= report_at) {
            uint32_t scans = atomic_load_explicit(&scanout_frames, memory_order_relaxed);
            uint32_t presents = atomic_load_explicit(&presented_frames, memory_order_relaxed);
            printf("RP2350 screen=%u scan=%lu present=%lu render_max_us=%lu colors=%lu "
                   "budget_misses=%lu palette_faults=%lu scanout_fault=%u sys_hz=%lu\n",
                   (unsigned)screen, (unsigned long)(scans - last_scans),
                   (unsigned long)(presents - last_presents),
                   (unsigned long)max_render_us, (unsigned long)max_palette,
                   (unsigned long)budget_misses, (unsigned long)palette_faults,
                   atomic_load_explicit(&scanout_fault, memory_order_relaxed),
                   (unsigned long)clock_get_hz(clk_sys));
            last_scans = scans;
            last_presents = presents;
            max_render_us = max_palette = budget_misses = palette_faults = 0;
            report_at = begin + 1000000;
        }
        sleep_until(from_us_since_boot(begin + FRAME_PERIOD_US));
    }
}

int main(void) {
    stdio_init_all();
    gpio_init(BSP_LCD_BL_PIN);
    gpio_set_dir(BSP_LCD_BL_PIN, GPIO_OUT);
    gpio_put(BSP_LCD_BL_PIN, 0);

    multicore_launch_core1_with_stack(render_loop, render_stack, sizeof(render_stack));
    absolute_time_t deadline = make_timeout_time_ms(1000);
    while (!atomic_load_explicit(&first_frame_ready, memory_order_acquire)) {
        if (time_reached(deadline)) panic("First render timed out");
        tight_loop_contents();
    }
    start_scanout();

    // Give the timing engine two complete frames before enabling the backlight.
    deadline = make_timeout_time_ms(100);
    while (atomic_load_explicit(&scanout_frames, memory_order_acquire) < 3 &&
           !atomic_load_explicit(&scanout_fault, memory_order_acquire) && !time_reached(deadline)) {
        tight_loop_contents();
    }
    uint32_t irq = save_and_disable_interrupts();
    if (!atomic_load_explicit(&scanout_fault, memory_order_relaxed)) {
        if (atomic_load_explicit(&scanout_frames, memory_order_relaxed) >= 3) {
            gpio_put(BSP_LCD_BL_PIN, 1);
        } else {
            atomic_store_explicit(&scanout_fault, SCANOUT_NO_VSYNC, memory_order_release);
            gpio_set_irq_enabled(BSP_LCD_VSYNC_PIN, GPIO_IRQ_EDGE_FALL, false);
        }
    }
    restore_interrupts(irq);

    atomic_store_explicit(&scanout_running, true, memory_order_release);
    while (true) __wfi();
}
