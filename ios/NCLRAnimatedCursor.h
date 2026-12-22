#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

// RIFF ACON. Offsets refer to the caller's original data; no pointers escape.
typedef struct {
    uint32_t offset, length, width, height;
} NCLRAniFrame;
typedef struct {
    uint32_t index, ticks;
} NCLRAniStep;
typedef struct {
    uint32_t frameCount, stepCount;
    NCLRAniFrame frames[128];
    NCLRAniStep steps[1024];
} NCLRAni;

static inline uint32_t NCLRAniU32(const uint8_t *p) {
    return p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}

// CUR and ICO have the same directory layout. Use the largest image in
// each frame, disregarding the embedded hotspot in favor of (0, 0).
static inline bool NCLRAniIcon(const uint8_t *p, uint32_t size, uint32_t base, NCLRAniFrame *out) {
    if (size < 6 || p[0] || p[1] || (p[2] != 1 && p[2] != 2) || p[3]) return false;
    uint32_t count = p[4] | (p[5] << 8);
    if (!count || count > (size - 6) / 16) return false;
    NCLRAniFrame best = {0};
    for (uint32_t i = 0; i < count; i++) {
        const uint8_t *e = p + 6 + 16 * i;
        uint32_t w = e[0] ? e[0] : 256, h = e[1] ? e[1] : 256;
        uint32_t n = NCLRAniU32(e + 8), off = NCLRAniU32(e + 12);
        if (off < 6 + count * 16 || off > size || n > size - off || n < 8) return false;
        if (w * h > best.width * best.height)
            best = (NCLRAniFrame){base + off, n, w, h};
    }
    *out = best;
    return true;
}

static inline bool NCLRAniParse(const uint8_t *data, size_t size, NCLRAni *out) {
    if (!data || !out || size < 12 || size > 8 * 1024 * 1024 ||
        memcmp(data, "RIFF", 4) || memcmp(data + 8, "ACON", 4) ||
        NCLRAniU32(data + 4) != size - 8) return false;
    const uint8_t *header = NULL, *rates = NULL, *seq = NULL;
    uint32_t rateSize = 0, seqSize = 0, frames = 0, pixels = 0;
    for (size_t pos = 12; pos < size;) {
        if (size - pos < 8) return false;
        const uint8_t *tag = data + pos, *p = tag + 8;
        uint32_t n = NCLRAniU32(tag + 4);
        pos += 8;
        if (n > size - pos || (n & 1) > size - pos - n) return false;
        if (!memcmp(tag, "anih", 4)) {
            if (header || n < 36 || NCLRAniU32(p) != 36) return false;
            header = p;
        } else if (!memcmp(tag, "rate", 4)) {
            if (rates) return false;
            rates = p; rateSize = n;
        } else if (!memcmp(tag, "seq ", 4)) {
            if (seq) return false;
            seq = p; seqSize = n;
        } else if (!memcmp(tag, "LIST", 4) && n >= 4 && !memcmp(p, "fram", 4)) {
            for (uint32_t j = 4; j < n;) {
                if (n - j < 8) return false;
                const uint8_t *chunk = p + j;
                uint32_t len = NCLRAniU32(chunk + 4);
                j += 8;
                if (len > n - j || (len & 1) > n - j - len) return false;
                if (!memcmp(chunk, "icon", 4)) {
                    if (frames >= 128 || !NCLRAniIcon(p + j, len, (uint32_t)pos + j,
                                                      &out->frames[frames])) return false;
                    pixels += out->frames[frames].width * out->frames[frames].height;
                    if (pixels > 4 * 1024 * 1024) return false;
                    frames++;
                }
                j += len + (len & 1);
            }
        }
        pos += n + (n & 1);
    }
    if (!header || !frames || NCLRAniU32(header + 4) != frames) return false;
    uint32_t steps = NCLRAniU32(header + 8), ticks = NCLRAniU32(header + 28);
    uint32_t flags = NCLRAniU32(header + 32);
    if (!(flags & 1) || !steps || steps > 1024 || ((flags & 2) && !seq) ||
        (seq && seqSize != steps * 4) || (rates && rateSize != steps * 4)) return false;
    for (uint32_t i = 0; i < steps; i++) {
        uint32_t index = seq ? NCLRAniU32(seq + 4 * i) : i % frames;
        uint32_t delay = rates ? NCLRAniU32(rates + 4 * i) : ticks;
        if (index >= frames) return false;
        if (!delay) delay = ticks ? ticks : 1;
        out->steps[i] = (NCLRAniStep){index, delay};
    }
    out->frameCount = frames;
    out->stepCount = steps;
    return true;
}

static inline NCLRAniFrame NCLRAniGetFrame(const NCLRAni *ani, uint32_t i) {
    return ani->frames[i];
}
static inline NCLRAniStep NCLRAniGetStep(const NCLRAni *ani, uint32_t i) {
    return ani->steps[i];
}
