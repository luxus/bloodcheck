#ifdef _WIN32

#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

// Must match win_native.c so the hook ignores only Vein's own SendInput events,
// not synthetic input from remote desktop / streaming clients (RDP, Parsec, Sunshine, etc.).
#define VEIN_SENDINPUT_TAG ((ULONG_PTR)0x5645494Eu)

#define MAX_HOOK_BINDINGS 64u
#define HOOK_QUEUE_CAP    64u

#define HOOK_SCOPE_POE2_ONLY    0
#define HOOK_SCOPE_POE2_OR_SELF 1
#define HOOK_SCOPE_GLOBAL       2

#define WIN_HOTKEY_ID_FIND_ITEM          10001
#define WIN_HOTKEY_ID_OPEN_WIKI          10002
#define WIN_HOTKEY_ID_OPEN_COE           10003
#define WIN_HOTKEY_ID_STASH_SCROLL_LEFT  10004
#define WIN_HOTKEY_ID_STASH_SCROLL_RIGHT 10005

#if defined(_MSC_VER)
#define VEIN_TLS __declspec(thread)
#else
#define VEIN_TLS __thread
#endif

extern int32_t vein_platform_win_is_poe2_foreground(void);

typedef struct {
    int32_t id;
    uint16_t vk;
    uint8_t req_mods;
    uint8_t scope;
} HookBinding;

typedef struct {
    int32_t id;
    int32_t phys_mods;
} HookEvent;

typedef struct {
    HANDLE thread;
    HANDLE ready_ev;
    DWORD thread_id;
    DWORD ui_tid;
    DWORD self_pid;
    HHOOK hook;
    HHOOK mouse_hook;
    CRITICAL_SECTION cs;
    HookBinding bindings[MAX_HOOK_BINDINGS];
    size_t binding_count;
    HookEvent queue[HOOK_QUEUE_CAP];
    size_t head;
    size_t tail;
    int paused;
    int stash_scroll_enabled;
    int stash_scroll_reverse;
    int started;
    uint8_t phys_mods;
    ULONGLONG mod_down_tick[8];
    uint8_t consumed_vk[256];
    HWND cached_fg_hwnd;
    int cached_fg_kind;
} WinHotkeyHook;

static VEIN_TLS WinHotkeyHook *tl_hk = NULL;

static int specific_mod_bit(uint32_t vk) {
    switch (vk) {
        case VK_LCONTROL: return 0;
        case VK_RCONTROL: return 1;
        case VK_LMENU:    return 2;
        case VK_RMENU:    return 3;
        case VK_LSHIFT:   return 4;
        case VK_RSHIFT:   return 5;
        case VK_LWIN:     return 6;
        case VK_RWIN:     return 7;
        default:          return -1;
    }
}

static int specific_vk_for_bit(int bit) {
    switch (bit) {
        case 0: return VK_LCONTROL;
        case 1: return VK_RCONTROL;
        case 2: return VK_LMENU;
        case 3: return VK_RMENU;
        case 4: return VK_LSHIFT;
        case 5: return VK_RSHIFT;
        case 6: return VK_LWIN;
        case 7: return VK_RWIN;
        default: return 0;
    }
}

static int generic_vk_for_bit(int bit) {
    switch (bit) {
        case 0:
        case 1: return VK_CONTROL;
        case 2:
        case 3: return VK_MENU;
        case 4:
        case 5: return VK_SHIFT;
        default: return 0;
    }
}

static int is_modifier_vk(uint32_t vk) {
    return specific_mod_bit(vk) >= 0 || vk == VK_CONTROL || vk == VK_MENU || vk == VK_SHIFT;
}

static void update_modifier_state(WinHotkeyHook *hk, uint32_t vk, DWORD flags, bool pressed, ULONGLONG now) {
    int bit = specific_mod_bit(vk);
    if (bit >= 0) {
        if (pressed) {
            hk->phys_mods |= (uint8_t)(1u << bit);
            hk->mod_down_tick[bit] = now;
        } else {
            hk->phys_mods &= (uint8_t)~(1u << bit);
        }
        return;
    }

    int left_bit = -1;
    int right_bit = -1;
    if (vk == VK_CONTROL) {
        left_bit = 0;
        right_bit = 1;
    } else if (vk == VK_MENU) {
        left_bit = 2;
        right_bit = 3;
    } else if (vk == VK_SHIFT) {
        left_bit = 4;
        right_bit = 5;
    } else {
        return;
    }

    if (pressed) {
        int chosen = (flags & LLKHF_EXTENDED) ? right_bit : left_bit;
        hk->phys_mods |= (uint8_t)(1u << chosen);
        hk->mod_down_tick[chosen] = now;
    } else {
        if (GetAsyncKeyState(specific_vk_for_bit(left_bit)) >= 0) {
            hk->phys_mods &= (uint8_t)~(1u << left_bit);
        }
        if (GetAsyncKeyState(specific_vk_for_bit(right_bit)) >= 0) {
            hk->phys_mods &= (uint8_t)~(1u << right_bit);
        }
    }
}

static uint8_t reconcile_phys_mods(WinHotkeyHook *hk, ULONGLONG now) {
    uint8_t eff = hk->phys_mods;
    for (int bit = 0; bit < 8; bit++) {
        uint8_t mask = (uint8_t)(1u << bit);
        int svk = specific_vk_for_bit(bit);
        int gvk = generic_vk_for_bit(bit);
        if (GetAsyncKeyState(svk) < 0) {
            eff |= mask;
            hk->phys_mods |= mask;
            hk->mod_down_tick[bit] = now;
        } else if ((eff & mask) != 0u && (now - hk->mod_down_tick[bit]) > 250uLL) {
            if (gvk == 0 || GetAsyncKeyState(gvk) >= 0) {
                eff &= (uint8_t)~mask;
                hk->phys_mods &= (uint8_t)~mask;
            }
        }
    }
    return eff;
}

static uint8_t logical_mods_from_phys(uint8_t eff_phys) {
    uint8_t logical = 0u;
    if ((eff_phys & 0x03u) != 0u || GetAsyncKeyState(VK_CONTROL) < 0) logical |= 1u;
    if ((eff_phys & 0x0Cu) != 0u || GetAsyncKeyState(VK_MENU) < 0)    logical |= 2u;
    if ((eff_phys & 0x30u) != 0u || GetAsyncKeyState(VK_SHIFT) < 0)   logical |= 4u;
    if ((eff_phys & 0xC0u) != 0u)                                      logical |= 8u;
    return logical;
}

static int query_fg_kind(WinHotkeyHook *hk) {
    HWND fg = GetForegroundWindow();
    if (!fg) {
        return 0;
    }
    if (fg == hk->cached_fg_hwnd) {
        return hk->cached_fg_kind;
    }
    DWORD pid = 0;
    GetWindowThreadProcessId(fg, &pid);
    int kind = 0;
    if (pid == hk->self_pid) {
        kind = 2;
    } else if (vein_platform_win_is_poe2_foreground() != 0) {
        kind = 1;
    }
    hk->cached_fg_hwnd = fg;
    hk->cached_fg_kind = kind;
    return kind;
}

static void enqueue_event(WinHotkeyHook *hk, int32_t id, int32_t phys_mods) {
    EnterCriticalSection(&hk->cs);
    size_t next = (hk->tail + 1u) % HOOK_QUEUE_CAP;
    if (next != hk->head) {
        hk->queue[hk->tail].id = id;
        hk->queue[hk->tail].phys_mods = phys_mods;
        hk->tail = next;
    }
    LeaveCriticalSection(&hk->cs);
    if (hk->ui_tid != 0) {
        PostThreadMessageW(hk->ui_tid, WM_NULL, 0, 0);
    }
}

static LRESULT CALLBACK ll_keyboard_proc(int code, WPARAM wp, LPARAM lp) {
    WinHotkeyHook *hk = tl_hk;
    if (code != HC_ACTION || lp == 0 || !hk) {
        return CallNextHookEx(NULL, code, wp, lp);
    }
    const KBDLLHOOKSTRUCT *kb = (const KBDLLHOOKSTRUCT *)lp;
    if (kb->dwExtraInfo == VEIN_SENDINPUT_TAG) {
        return CallNextHookEx(NULL, code, wp, lp);
    }

    UINT msg = (UINT)wp;
    bool pressed = (msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN);
    bool released = (msg == WM_KEYUP || msg == WM_SYSKEYUP);
    if (!pressed && !released) {
        return CallNextHookEx(NULL, code, wp, lp);
    }

    uint32_t vk = (uint32_t)kb->vkCode;
    ULONGLONG now = GetTickCount64();
    if (is_modifier_vk(vk)) {
        update_modifier_state(hk, vk, kb->flags, pressed, now);
        // Never consume modifier edges so Ctrl/Alt/Shift/Win cannot stick.
        return CallNextHookEx(NULL, code, wp, lp);
    }

    if (vk >= 256u) {
        return CallNextHookEx(NULL, code, wp, lp);
    }

    if (released) {
        if (hk->consumed_vk[vk] != 0u) {
            hk->consumed_vk[vk] = 0u;
            return 1;
        }
        return CallNextHookEx(NULL, code, wp, lp);
    }

    if (hk->consumed_vk[vk] != 0u) {
        return 1;
    }

    uint8_t eff_phys = reconcile_phys_mods(hk, now);
    uint8_t eff_logical = logical_mods_from_phys(eff_phys);

    bool matched = false;
    int32_t match_id = 0;
    uint8_t match_scope = 0u;

    EnterCriticalSection(&hk->cs);
    if (!hk->paused) {
        for (size_t i = 0; i < hk->binding_count; i++) {
            if (hk->bindings[i].vk == (uint16_t)vk && hk->bindings[i].req_mods == eff_logical) {
                matched = true;
                match_id = hk->bindings[i].id;
                match_scope = hk->bindings[i].scope;
                break;
            }
        }
    }
    LeaveCriticalSection(&hk->cs);

    if (!matched) {
        return CallNextHookEx(NULL, code, wp, lp);
    }

    bool allowed = false;
    if (match_scope == HOOK_SCOPE_GLOBAL) {
        allowed = true;
    } else {
        int fg_kind = query_fg_kind(hk);
        if (match_scope == HOOK_SCOPE_POE2_OR_SELF) {
            allowed = (fg_kind == 1 || fg_kind == 2);
        } else {
            allowed = (fg_kind == 1);
        }
    }

    if (!allowed) {
        return CallNextHookEx(NULL, code, wp, lp);
    }

    hk->consumed_vk[vk] = 1u;
    enqueue_event(hk, match_id, (int32_t)eff_phys);
    return 1;
}

static LRESULT CALLBACK ll_mouse_proc(int code, WPARAM wp, LPARAM lp) {
    WinHotkeyHook *hk = tl_hk;
    if (code != HC_ACTION || lp == 0 || !hk || wp != WM_MOUSEWHEEL) {
        return CallNextHookEx(NULL, code, wp, lp);
    }
    const MSLLHOOKSTRUCT *ms = (const MSLLHOOKSTRUCT *)lp;
    if (ms->dwExtraInfo == VEIN_SENDINPUT_TAG) {
        return CallNextHookEx(NULL, code, wp, lp);
    }
    int enabled = 0;
    int reverse = 0;
    int paused = 0;
    EnterCriticalSection(&hk->cs);
    enabled = hk->stash_scroll_enabled;
    reverse = hk->stash_scroll_reverse;
    paused = hk->paused;
    LeaveCriticalSection(&hk->cs);
    if (!enabled || paused) {
        return CallNextHookEx(NULL, code, wp, lp);
    }
    uint8_t eff_phys = reconcile_phys_mods(hk, GetTickCount64());
    uint8_t eff_logical = logical_mods_from_phys(eff_phys);
    if (eff_logical != 1u) {
        return CallNextHookEx(NULL, code, wp, lp);
    }
    if (query_fg_kind(hk) != 1) {
        return CallNextHookEx(NULL, code, wp, lp);
    }
    short delta = (short)HIWORD(ms->mouseData);
    if (delta == 0) {
        return CallNextHookEx(NULL, code, wp, lp);
    }
    bool scroll_up = delta > 0;
    bool go_left = reverse ? !scroll_up : scroll_up;
    enqueue_event(
        hk,
        go_left ? WIN_HOTKEY_ID_STASH_SCROLL_LEFT : WIN_HOTKEY_ID_STASH_SCROLL_RIGHT,
        (int32_t)eff_phys
    );
    // Suppress PoE 2 camera zoom while Ctrl+MWheel switches stash tabs.
    return 1;
}

static DWORD WINAPI win_hotkey_thread(LPVOID param) {
    WinHotkeyHook *hk = (WinHotkeyHook *)param;
    MSG msg;
    PeekMessageW(&msg, NULL, WM_USER, WM_USER, PM_NOREMOVE);

    tl_hk = hk;
    hk->thread_id = GetCurrentThreadId();
    hk->hook = SetWindowsHookExW(WH_KEYBOARD_LL, ll_keyboard_proc, NULL, 0);
    if (!hk->hook) {
        tl_hk = NULL;
        SetEvent(hk->ready_ev);
        return 1;
    }
    hk->mouse_hook = SetWindowsHookExW(WH_MOUSE_LL, ll_mouse_proc, NULL, 0);
    hk->started = 1;
    SetEvent(hk->ready_ev);

    while (GetMessageW(&msg, NULL, 0, 0) > 0) {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    if (hk->mouse_hook) {
        UnhookWindowsHookEx(hk->mouse_hook);
        hk->mouse_hook = NULL;
    }
    if (hk->hook) {
        UnhookWindowsHookEx(hk->hook);
        hk->hook = NULL;
    }
    tl_hk = NULL;
    return 0;
}

int64_t vein_platform_win_hotkey_start(void) {
    WinHotkeyHook *hk = (WinHotkeyHook *)calloc(1, sizeof(WinHotkeyHook));
    if (!hk) {
        return 0;
    }
    InitializeCriticalSection(&hk->cs);
    hk->ui_tid = GetCurrentThreadId();
    hk->self_pid = GetCurrentProcessId();
    hk->ready_ev = CreateEventW(NULL, TRUE, FALSE, NULL);
    if (!hk->ready_ev) {
        DeleteCriticalSection(&hk->cs);
        free(hk);
        return 0;
    }
    hk->thread = CreateThread(NULL, 0, win_hotkey_thread, hk, 0, NULL);
    if (!hk->thread) {
        CloseHandle(hk->ready_ev);
        DeleteCriticalSection(&hk->cs);
        free(hk);
        return 0;
    }
    WaitForSingleObject(hk->ready_ev, 5000);
    CloseHandle(hk->ready_ev);
    hk->ready_ev = NULL;
    if (!hk->started) {
        DWORD wr = WaitForSingleObject(hk->thread, 5000);
        if (wr == WAIT_OBJECT_0) {
            CloseHandle(hk->thread);
            DeleteCriticalSection(&hk->cs);
            free(hk);
        }
        return 0;
    }
    return (int64_t)(intptr_t)hk;
}

void vein_platform_win_hotkey_clear(int64_t handle) {
    if (handle == 0) {
        return;
    }
    WinHotkeyHook *hk = (WinHotkeyHook *)(intptr_t)handle;
    EnterCriticalSection(&hk->cs);
    hk->binding_count = 0u;
    LeaveCriticalSection(&hk->cs);
}

int32_t vein_platform_win_hotkey_add(int64_t handle, int32_t id, int32_t vk, int32_t mods_mask, int32_t scope) {
    if (handle == 0 || id <= 0 || vk <= 0 || vk >= 256) {
        return 0;
    }
    WinHotkeyHook *hk = (WinHotkeyHook *)(intptr_t)handle;
    EnterCriticalSection(&hk->cs);
    int32_t ok = 0;
    if (hk->binding_count < MAX_HOOK_BINDINGS) {
        HookBinding *b = &hk->bindings[hk->binding_count++];
        b->id = id;
        b->vk = (uint16_t)vk;
        b->req_mods = (uint8_t)(mods_mask & 0x0F);
        b->scope = (uint8_t)((scope >= 0 && scope <= 2) ? scope : 0);
        ok = 1;
    }
    LeaveCriticalSection(&hk->cs);
    return ok;
}

void vein_platform_win_hotkey_set_paused(int64_t handle, int32_t paused) {
    if (handle == 0) {
        return;
    }
    WinHotkeyHook *hk = (WinHotkeyHook *)(intptr_t)handle;
    EnterCriticalSection(&hk->cs);
    hk->paused = paused != 0 ? 1 : 0;
    LeaveCriticalSection(&hk->cs);
}

void vein_platform_win_hotkey_set_stash_scroll(int64_t handle, int32_t enabled, int32_t reverse) {
    if (handle == 0) {
        return;
    }
    WinHotkeyHook *hk = (WinHotkeyHook *)(intptr_t)handle;
    EnterCriticalSection(&hk->cs);
    hk->stash_scroll_enabled = enabled != 0 ? 1 : 0;
    hk->stash_scroll_reverse = reverse != 0 ? 1 : 0;
    LeaveCriticalSection(&hk->cs);
}

int32_t vein_platform_win_hotkey_poll(int64_t handle, int32_t *out_id, int32_t *out_mods_mask) {
    if (handle == 0 || !out_id || !out_mods_mask) {
        return 0;
    }
    WinHotkeyHook *hk = (WinHotkeyHook *)(intptr_t)handle;
    int32_t got = 0;
    EnterCriticalSection(&hk->cs);
    if (hk->head != hk->tail) {
        *out_id = hk->queue[hk->head].id;
        *out_mods_mask = hk->queue[hk->head].phys_mods;
        hk->head = (hk->head + 1u) % HOOK_QUEUE_CAP;
        got = 1;
    }
    LeaveCriticalSection(&hk->cs);
    return got;
}

void vein_platform_win_hotkey_stop(int64_t handle) {
    if (handle == 0) {
        return;
    }
    WinHotkeyHook *hk = (WinHotkeyHook *)(intptr_t)handle;
    if (hk->thread_id != 0) {
        PostThreadMessageW(hk->thread_id, WM_QUIT, 0, 0);
    }
    if (hk->thread) {
        DWORD wr = WaitForSingleObject(hk->thread, 5000);
        CloseHandle(hk->thread);
        if (wr != WAIT_OBJECT_0) {
            return;
        }
    }
    DeleteCriticalSection(&hk->cs);
    free(hk);
}

#endif
