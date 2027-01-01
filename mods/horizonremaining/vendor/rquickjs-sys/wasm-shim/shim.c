// OS-tail shims for wasm32-unknown-unknown: everything here is a no-op or
// pure, and time comes from an ordinary symbol that the module itself links.
//
// This file is compiled into libquickjs.a for the wasm32-unknown-unknown
// target only. Because it lands in the same archive as quickjs.o, lld resolves
// it to a fixpoint before ever reaching wasi-libc, so each definition here
// keeps the corresponding wasi-libc member (and its wasi imports) out of the
// link entirely.
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/time.h>
#include <time.h>

// Microseconds since the unix epoch, resolved at link time by the module's
// own `__rquickjs_host_now_us` definition (Rust `#[unsafe(no_mangle)]`).
// Declaring it without an `env` import attribute lets wasm-ld satisfy it
// internally and avoids an unresolved host import in the shared module.
extern double __rquickjs_host_now_us(void);

int gettimeofday(struct timeval *restrict tv, void *restrict tz) {
    (void)tz;
    long long us = (long long)__rquickjs_host_now_us();
    tv->tv_sec = (time_t)(us / 1000000);
    tv->tv_usec = (suseconds_t)(us % 1000000);
    return 0;
}

int clock_gettime(clockid_t clock, struct timespec *ts) {
    (void)clock;
    long long us = (long long)__rquickjs_host_now_us();
    ts->tv_sec = (time_t)(us / 1000000);
    ts->tv_nsec = (long)((us % 1000000) * 1000);
    return 0;
}

// sandboxed scripts run in UTC: no tz database, offset 0. quickjs only reads
// tm_gmtoff on this path.
struct tm *localtime_r(const time_t *restrict t, struct tm *restrict tm) {
    (void)t;
    memset(tm, 0, sizeof(*tm));
    return tm;
}

// QuickJS seeds its hash tables and Math.random from OS entropy. The clock is
// the only authority available here, so mix it with xorshift64* instead of
// pulling in wasi-libc's random_get import.
int getentropy(void *buffer, size_t length) {
    static uint64_t state;
    if (!state) {
        state = (uint64_t)__rquickjs_host_now_us() | 1;
    }
    uint8_t *out = (uint8_t *)buffer;
    while (length > 0) {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        *out++ = (uint8_t)((state * 2685821657736338717ULL) >> 56);
        length--;
    }
    return 0;
}

_Noreturn void abort(void) { __builtin_trap(); }

_Noreturn void __assert_fail(const char *expr, const char *file, int line,
                             const char *func) {
    (void)expr;
    (void)file;
    (void)line;
    (void)func;
    __builtin_trap();
}

// stdout/stderr do not exist here; the dump/debug paths become no-ops and the
// musl FILE machinery (and its fd_write imports) is never pulled in.
int fprintf(FILE *restrict f, const char *restrict fmt, ...) {
    (void)f;
    (void)fmt;
    return 0;
}
int fputc(int c, FILE *f) {
    (void)f;
    return c;
}
int putchar(int c) { return c; }
int fputs(const char *restrict s, FILE *restrict f) {
    (void)s;
    (void)f;
    return 0;
}
// no fwrite shim: musl's fwrite.o also defines __fwritex, which the snprintf
// core pulls in, so shimming fwrite would collide.
int fflush(FILE *f) {
    (void)f;
    return 0;
}

// The stdio backends. `printf` pulls in stdout.o for `__stdout_FILE`, whose
// FILE initialiser names these three; `__stdout_write` in turn names
// `__stdio_write` and `__isatty`. Left to wasi-libc those five members are the
// sole source of the `fd_write` / `fd_seek` / `fd_close` / `fd_fdstat_get`
// imports, so defining them here removes the last wasi import from the module.
// Signatures must match musl's `stdio_impl.h` exactly or wasm-ld rejects the
// indirect calls through the FILE vtable.
size_t __stdio_write(FILE *f, const unsigned char *buf, size_t len) {
    (void)f;
    (void)buf;
    return len;
}

size_t __stdout_write(FILE *f, const unsigned char *buf, size_t len) {
    (void)f;
    (void)buf;
    return len;
}

off_t __stdio_seek(FILE *f, off_t off, int whence) {
    (void)f;
    (void)off;
    (void)whence;
    return -1;
}

int __stdio_close(FILE *f) {
    (void)f;
    return 0;
}

int __isatty(int fd) {
    (void)fd;
    return 0;
}

// no `__towrite` shim either: `__fwritex` calls it to arm the write buffer of
// the stack FILE that `snprintf` builds, so stubbing it corrupts every
// number-to-string conversion quickjs performs.

// strerror_l is a weak symbol in wasi-libc; wasi-libc built without locale
// support leaves an undefined weak reference when the archive member is not
// selected, producing an unresolved `env.strerror_l` import. Provide a pure
// static message table so quickjs never imports strerror_l from the host.
char *strerror_l(int e, locale_t loc) {
    (void)loc;
    switch (e) {
        case 0: return (char *)"No error information";
        case 1: return (char *)"Operation not permitted";
        case 2: return (char *)"No such file or directory";
        case 5: return (char *)"Input/output error";
        case 9: return (char *)"Bad file descriptor";
        case 12: return (char *)"Out of memory";
        case 13: return (char *)"Permission denied";
        case 17: return (char *)"File exists";
        case 20: return (char *)"Not a directory";
        case 21: return (char *)"Is a directory";
        case 22: return (char *)"Invalid argument";
        case 24: return (char *)"Too many open files";
        case 28: return (char *)"No space left on device";
        case 36: return (char *)"File name too long";
        default: return (char *)"Unknown error";
    }
}

char *strerror(int e) { return strerror_l(e, (locale_t)0); }

// Remaining musl members that otherwise stay weak/undefined or pull in host
// imports in the shared module. None of these touch `snprintf`'s FILE path.
size_t fwrite_unlocked(const void *buf, size_t size, size_t nmemb, FILE *f) {
    (void)buf;
    (void)f;
    return size == 0 ? nmemb : nmemb;
}

int iprintf(const char *fmt, ...) {
    (void)fmt;
    return 0;
}

int __small_printf(const char *fmt, ...) {
    (void)fmt;
    return 0;
}

void *memrchr(const void *s, int c, size_t n) {
    const unsigned char *p = (const unsigned char *)s + n;
    while (n--) {
        if (*--p == (unsigned char)c) {
            return (void *)p;
        }
    }
    return 0;
}

char *strchrnul(const char *s, int c) {
    while (*s && *s != (char)c) {
        ++s;
    }
    return (char *)s;
}
