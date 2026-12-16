#pragma once
#include <stdint.h>

#define GC_OK 0
#define GC_ERR_NOT_FOUND -1
#define GC_ERR_UNSUPPORTED -2
#define GC_ERR_PERMISSION -3
#define GC_ERR_IO -4

#define GC_UNIT_CAMERA 0
#define GC_UNIT_PROCESSING 1

// Deve restare identica alla struct `GcCamera` in src/backend/macos.rs.
typedef struct {
    uint32_t location;
    uint16_t vendor_id;
    uint16_t product_id;
    uint8_t interface_number;
    uint8_t camera_terminal_id;
    uint8_t processing_unit_id;
    uint8_t _pad;
    char name[128];
    char serial[64];
} gc_camera;

// Riempie `out` con fino a `max` camere UVC. Restituisce il numero trovato o < 0.
int gc_list(gc_camera *out, int max);

// Richiesta di classe UVC. `request`: 0x01 SET_CUR, 0x81 GET_CUR, 0x82 GET_MIN,
// 0x83 GET_MAX, 0x84 GET_RES, 0x86 GET_INFO, 0x87 GET_DEF.
int gc_request(uint32_t location, uint8_t request, uint8_t unit, uint8_t selector, void *data,
               uint16_t length);

// Deve restare identica alla struct `GcMode` in src/backend/macos.rs.
typedef struct {
    uint16_t width;
    uint16_t height;
    uint32_t min_interval;  // in unita da 100 ns (0 = sconosciuto)
    char format[8];         // "YUY2", "MJPG", "H264"...
} gc_mode;

// Legge i modi video dai descrittori Video Streaming del dispositivo.
// Restituisce il numero di modi trovati o < 0.
int gc_modes(uint32_t location, gc_mode *out, int max);
