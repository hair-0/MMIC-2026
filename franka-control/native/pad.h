#pragma once
#include <stdint.h>

// FFI boundary. All calls, including destruction, stay on one input thread.
typedef struct {
    int32_t index, instance, axes, buttons, hats, mapped;
    char guid[33], name[256];
} Device;
int mmic_init(void);
void mmic_shutdown(void);
const char *mmic_error(void);
int mmic_count(void);
int mmic_info(int index, Device *d);
void *mmic_open(int index, int instance);
void mmic_close(void *handle);
int mmic_read(void *handle, int16_t axes[6], uint8_t buttons[15]);
