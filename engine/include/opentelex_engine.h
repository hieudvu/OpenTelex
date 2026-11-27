/*
 * OpenTelex engine — C interface to the Rust Telex engine (engine/src/ffi.rs).
 *
 * One engine per input context. Feed it every key-down; it answers either
 * "let the key through" or "delete N characters, type this text instead".
 * Not thread safe: call it from the event-tap thread only.
 */
#ifndef OPENTELEX_ENGINE_H
#define OPENTELEX_ENGINE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define OT_MAX_TEXT 64

/* Special keys for ot_engine_key (anything else is a printable ASCII character,
 * lowercase for letters, with shift / caps lock passed separately). */
#define OT_KEY_BACKSPACE  0x08u
#define OT_KEY_TAB        0x09u
#define OT_KEY_ENTER      0x0Du
#define OT_KEY_ESC        0x1Bu
#define OT_KEY_NAVIGATION 0x110000u /* arrows, Home, End, Page Up/Down */
#define OT_KEY_OTHER      0x110001u

enum {
    OT_METHOD_TELEX = 0,
    OT_METHOD_SIMPLE_TELEX_1 = 1,
    OT_METHOD_SIMPLE_TELEX_2 = 2,
};

enum {
    OT_ACTION_PASS = 0,             /* let the key event through unchanged */
    OT_ACTION_REPLACE = 1,          /* swallow the key, send backspaces, type text */
    OT_ACTION_REPLACE_THEN_KEY = 2, /* like REPLACE, then send the pressed key itself */
};

typedef struct OTEngine OTEngine;

typedef struct {
    uint8_t method;          /* OT_METHOD_* */
    uint8_t spell_check;
    uint8_t modern_tone;     /* oà, uý instead of òa, úy */
    uint8_t restore_invalid; /* put the typed keys back at word end if not Vietnamese */
    uint8_t allow_zfwj;
    uint8_t upper_first;     /* capitalise the first letter of a sentence */
    uint8_t autocorrect;     /* at a space, fix a word one slip away from Vietnamese (nguwowf -> người) */
    uint8_t keep_english;    /* at word end, keep the keys of an English word (test, not tét) */
    uint8_t learn;           /* learn typos the person repairs, and fixes they undo */
    uint8_t regional;        /* fix regional spelling slips (n/l, s/x, tr/ch, d/gi/r) by the word next to them */
    uint8_t english_mode;    /* English mode: no Telex composition, only English autocorrect */
} OTOptions;

typedef struct {
    uint8_t action;      /* OT_ACTION_* */
    uint16_t backspaces;
    uint16_t len;
    uint32_t text[OT_MAX_TEXT]; /* UTF-32 code points, `len` of them */
} OTResult;

OTEngine *ot_engine_new(void);
void ot_engine_free(OTEngine *engine);
void ot_engine_set_options(OTEngine *engine, const OTOptions *opts);
/* Forget the current line (mouse click, app switch, cursor moved). */
void ot_engine_reset(OTEngine *engine);

/* The text is about to be left (a click, Cmd+Enter): a fix still waiting for the end of the
   sentence ("giẵ." on the next space) is made now. out->action is PASS when there is none. */
void ot_engine_flush(OTEngine *engine, OTResult *out);
/* The cursor was put right after `before` (UTF-8 text already on screen, e.g. read through
 * Accessibility): the next keys carry on the word that ends it ("giua" then x: "giũa"). */
void ot_engine_resume(OTEngine *engine, const char *before);
/* Spell checking off for the rest of the current word. */
void ot_engine_temp_off_spelling(OTEngine *engine);
/* Telex off for the rest of the current word. */
void ot_engine_temp_off(OTEngine *engine);
void ot_engine_key(OTEngine *engine, uint32_t key, bool shift, bool caps_lock, bool command, OTResult *out);

/* What the engine learned from this person (on this Mac only). The blob is UTF-8 text: a header
 * line, then per entry "keys\tp|f\tword\tpoints\tday" (p: left as typed, f: fixed to word;
 * active from 3 points). Save it when take_dirty says so; load it at start. */
void ot_engine_learned_load(OTEngine *engine, const uint8_t *data, size_t len);
/* Writes the blob into out if cap is large enough; returns the blob size. */
size_t ot_engine_learned_encode(const OTEngine *engine, uint8_t *out, size_t cap);
bool ot_engine_learned_take_dirty(OTEngine *engine);
/* Today as a day number (days since 2000-01-01); unused entries fade after some weeks. */
void ot_engine_learned_set_day(OTEngine *engine, uint16_t day);
/* Forget the entry for these keys; NULL forgets everything. */
void ot_engine_learned_remove(OTEngine *engine, const char *keys);

/* The key for ot_engine_key from a macOS virtual key code (kVK_*, US positions). */
uint32_t ot_mac_key(uint16_t keycode);

/* Vietnamese / English remembered per app (bundle id). The saved blob is the
 * one OpenKey stored in UserDefaults "smartSwitchKey". Values: bit 0 = Vietnamese. */
typedef struct OTAppMemory OTAppMemory;
OTAppMemory *ot_app_memory_new(const uint8_t *data, size_t len);
void ot_app_memory_free(OTAppMemory *mem);
/* -1 if the app has no saved value yet */
int32_t ot_app_memory_get(const OTAppMemory *mem, const char *app);
void ot_app_memory_set(OTAppMemory *mem, const char *app, uint8_t value);
/* Forget one entry, or everything (NULL). */
void ot_app_memory_remove(OTAppMemory *mem, const char *app);
size_t ot_app_memory_count(const OTAppMemory *mem);
/* The index-th entry in key order: its key into out (NUL-terminated), returns its value or -1. */
int32_t ot_app_memory_entry(const OTAppMemory *mem, size_t index, char *out, size_t cap);
/* Writes the blob into out if cap is large enough; returns the blob size. */
size_t ot_app_memory_encode(const OTAppMemory *mem, uint8_t *out, size_t cap);

#ifdef __cplusplus
}
#endif

#endif /* OPENTELEX_ENGINE_H */
