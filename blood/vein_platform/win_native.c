#ifdef _WIN32

#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#include <shellapi.h>
#include <tlhelp32.h>
#include <limits.h>
#include <math.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static volatile LONG g_win_tmp_seq = 0;

static int utf8_to_wide(const char *src, wchar_t *dst, size_t dst_cap) {
    if (!src || !dst || dst_cap == 0) {
        return -1;
    }
    int n = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, src, -1, dst, (int)dst_cap);
    return n > 0 ? n : -1;
}

static int ensure_private_dir_w(const wchar_t *path) {
    wchar_t buf[32768];
    size_t len = wcslen(path);
    if (len == 0 || len >= 32768) {
        return -1;
    }
    memcpy(buf, path, (len + 1) * sizeof(wchar_t));
    size_t start = 1;
    if (len >= 3 && buf[1] == L':' && (buf[2] == L'\\' || buf[2] == L'/')) {
        start = 3;
    }
    for (size_t i = start; i < len; i++) {
        if (buf[i] == L'\\' || buf[i] == L'/') {
            wchar_t saved = buf[i];
            buf[i] = L'\0';
            if (buf[0] != L'\0' && !CreateDirectoryW(buf, NULL)) {
                if (GetLastError() != ERROR_ALREADY_EXISTS) {
                    return -1;
                }
            }
            buf[i] = saved;
        }
    }
    if (!CreateDirectoryW(buf, NULL) && GetLastError() != ERROR_ALREADY_EXISTS) {
        return -1;
    }
    return 0;
}

static int ascii_contains_icase(const char *haystack, const char *needle) {
    if (!haystack || !needle || needle[0] == '\0') {
        return 0;
    }
    size_t nlen = strlen(needle);
    for (const char *p = haystack; *p != '\0'; p++) {
        size_t i = 0;
        while (i < nlen && p[i] != '\0') {
            char a = p[i];
            char b = needle[i];
            if (a >= 'A' && a <= 'Z') a = (char)(a + ('a' - 'A'));
            if (b >= 'A' && b <= 'Z') b = (char)(b + ('a' - 'A'));
            if (a != b) break;
            i++;
        }
        if (i == nlen) {
            return 1;
        }
    }
    return 0;
}

// --- NativeFs (Windows) ---

int vein_platform_fs_mkdir_private(const char *path) {
    wchar_t wpath[4096];
    if (utf8_to_wide(path, wpath, 4096) < 0) {
        return -1;
    }
    return ensure_private_dir_w(wpath);
}

int vein_platform_fs_write_atomic_private(const char *dir_path, const char *file_path, const uint8_t *data, size_t data_len) {
    if (!dir_path || !file_path || !data) {
        return -1;
    }
    wchar_t wdir[4096];
    wchar_t wfile[4096];
    if (utf8_to_wide(dir_path, wdir, 4096) < 0 || utf8_to_wide(file_path, wfile, 4096) < 0) {
        return -1;
    }
    if (ensure_private_dir_w(wdir) != 0) {
        return -1;
    }
    wchar_t wtmp[4096];
    LONG seq = InterlockedIncrement(&g_win_tmp_seq);
    int n = _snwprintf(wtmp, 4096, L"%ls\\.settings.tmp.%lu.%ld", wdir, (unsigned long)GetCurrentProcessId(), (long)seq);
    if (n <= 0 || n >= 4096) {
        return -1;
    }
    HANDLE h = CreateFileW(
        wtmp,
        GENERIC_WRITE,
        0,
        NULL,
        CREATE_NEW,
        FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT,
        NULL
    );
    if (h == INVALID_HANDLE_VALUE) {
        return -1;
    }
    size_t off = 0;
    while (off < data_len) {
        size_t remain = data_len - off;
        DWORD chunk = remain > 0x7fffffffu ? 0x7fffffffu : (DWORD)remain;
        DWORD put = 0;
        if (!WriteFile(h, data + off, chunk, &put, NULL) || put == 0) {
            CloseHandle(h);
            DeleteFileW(wtmp);
            return -1;
        }
        off += (size_t)put;
    }
    if (!FlushFileBuffers(h)) {
        CloseHandle(h);
        DeleteFileW(wtmp);
        return -1;
    }
    CloseHandle(h);
    if (!MoveFileExW(wtmp, wfile, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)) {
        DeleteFileW(wtmp);
        return -1;
    }
    return 0;
}

int vein_platform_fs_append(const char *path, const uint8_t *data, size_t data_len) {
    if (!path || !data) {
        return -1;
    }
    wchar_t wpath[4096];
    if (utf8_to_wide(path, wpath, 4096) < 0) {
        return -1;
    }
    HANDLE h = CreateFileW(
        wpath,
        FILE_APPEND_DATA,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        NULL,
        OPEN_ALWAYS,
        FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT,
        NULL
    );
    if (h == INVALID_HANDLE_VALUE) {
        return -1;
    }
    size_t off = 0;
    while (off < data_len) {
        DWORD chunk = (data_len - off) > 0x7fffffffu ? 0x7fffffffu : (DWORD)(data_len - off);
        DWORD put = 0;
        if (!WriteFile(h, data + off, chunk, &put, NULL) || put == 0) {
            CloseHandle(h);
            return -1;
        }
        off += (size_t)put;
    }
    CloseHandle(h);
    return 0;
}

// --- LinuxNative stubs on Windows ---

int vein_platform_unix_request(const char *sock_path, const uint8_t *req, size_t req_len, uint8_t *out_buf, size_t out_cap, int timeout_ms) {
    (void)sock_path; (void)req; (void)req_len; (void)out_buf; (void)out_cap; (void)timeout_ms;
    return -1;
}
int vein_platform_unix_server_bind(const char *sock_path) { (void)sock_path; return -1; }
int vein_platform_unix_server_poll(int server_fd, uint8_t *out_buf, size_t out_cap) {
    (void)server_fd; (void)out_buf; (void)out_cap;
    return -1;
}
void vein_platform_unix_close(int fd, const char *unlink_path) { (void)fd; (void)unlink_path; }
int vein_platform_uinput_writable(void) { return -1; }
int vein_platform_uinput_open(void) { return -1; }
int vein_platform_uinput_emit(int fd, int keycode, int pressed) { (void)fd; (void)keycode; (void)pressed; return -1; }
void vein_platform_uinput_close(int fd) { (void)fd; }
int vein_platform_evdev_count_keyboards(void) { return 0; }
int vein_platform_evdev_open_all(int32_t *fds_out, size_t cap) { (void)fds_out; (void)cap; return 0; }
int vein_platform_evdev_poll(const int32_t *fds, size_t count, int32_t *out_code, int32_t *out_value) {
    (void)fds; (void)count; (void)out_code; (void)out_value;
    return 0;
}
void vein_platform_evdev_close_all(const int32_t *fds, size_t count) { (void)fds; (void)count; }
int vein_platform_evdev_open_mice(int32_t *fds_out, size_t max_fds) { (void)fds_out; (void)max_fds; return 0; }
int vein_platform_evdev_poll_wheel(const int32_t *fds, size_t count, int32_t *out_delta) {
    (void)fds; (void)count; (void)out_delta;
    return 0;
}
int vein_platform_evdev_open_gamepads(int32_t *fds_out, size_t max_fds) { (void)fds_out; (void)max_fds; return 0; }
int vein_platform_evdev_gamepad_abs_info(int32_t fd, int32_t axis_code, int32_t *out_min, int32_t *out_max) {
    (void)fd; (void)axis_code; (void)out_min; (void)out_max;
    return -1;
}
int vein_platform_evdev_gamepad_poll(
    const int32_t *fds,
    size_t count,
    int32_t *out_dev_idx,
    int32_t *out_type,
    int32_t *out_code,
    int32_t *out_value
) {
    (void)fds; (void)count; (void)out_dev_idx; (void)out_type; (void)out_code; (void)out_value;
    return 0;
}

// --- WindowsNative ---

int32_t vein_platform_win_cursor_pos(int32_t *out_x, int32_t *out_y) {
    if (!out_x || !out_y) {
        return -1;
    }
    POINT pt;
    pt.x = 0;
    pt.y = 0;
    if (!GetCursorPos(&pt)) {
        return -1;
    }
    *out_x = (int32_t)pt.x;
    *out_y = (int32_t)pt.y;
    return 0;
}

int32_t vein_platform_win_is_poe2_foreground(void) {
    HWND hwnd = GetForegroundWindow();
    if (!hwnd) {
        return 0;
    }
    wchar_t wtitle[256];
    int tlen = GetWindowTextW(hwnd, wtitle, 256);
    if (tlen > 0) {
        char title[1024];
        int n = WideCharToMultiByte(CP_UTF8, 0, wtitle, tlen, title, sizeof(title) - 1, NULL, NULL);
        if (n > 0) {
            title[n] = '\0';
            if (ascii_contains_icase(title, "path of exile 2")) {
                return 1;
            }
        }
    }
    DWORD pid = 0;
    GetWindowThreadProcessId(hwnd, &pid);
    if (pid == 0) {
        return 0;
    }
    HANDLE proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
    if (!proc) {
        return 0;
    }
    wchar_t wpath[1024];
    DWORD sz = 1024;
    int match = 0;
    if (QueryFullProcessImageNameW(proc, 0, wpath, &sz) && sz > 0) {
        char path[4096];
        int n = WideCharToMultiByte(CP_UTF8, 0, wpath, (int)sz, path, sizeof(path) - 1, NULL, NULL);
        if (n > 0) {
            path[n] = '\0';
            const char *base = path;
            for (const char *p = path; *p != '\0'; p++) {
                if (*p == '\\' || *p == '/') {
                    base = p + 1;
                }
            }
            if (ascii_contains_icase(base, "pathofexile")) {
                match = 1;
            }
        }
    }
    CloseHandle(proc);
    return match;
}

// Must match win_hotkeys.c so the WH_KEYBOARD_LL hook ignores only Vein's own synthetic input.
#define VEIN_SENDINPUT_TAG ((ULONG_PTR)0x5645494Eu)

typedef struct {
    DWORD pid;
    HWND hwnd;
} OwnWindowFind;

static BOOL CALLBACK find_own_window_proc(HWND hwnd, LPARAM lp) {
    OwnWindowFind *find = (OwnWindowFind *)lp;
    DWORD pid = 0;
    GetWindowThreadProcessId(hwnd, &pid);
    if (pid != find->pid || !IsWindowVisible(hwnd)) {
        return TRUE;
    }
    wchar_t cls[64];
    int n = GetClassNameW(hwnd, cls, 64);
    if (n > 0 && wcscmp(cls, L"BloodUiWindowClass") == 0) {
        find->hwnd = hwnd;
        return FALSE;
    }
    return TRUE;
}

int32_t vein_platform_win_focus_own_window(void) {
    OwnWindowFind find;
    find.pid = GetCurrentProcessId();
    find.hwnd = NULL;
    EnumWindows(find_own_window_proc, (LPARAM)&find);
    HWND hwnd = find.hwnd;
    if (!hwnd) {
        return 0;
    }
    HWND fg = GetForegroundWindow();
    if (fg == hwnd) {
        SetFocus(hwnd);
        return 1;
    }
    DWORD cur_tid = GetCurrentThreadId();
    DWORD fg_tid = fg ? GetWindowThreadProcessId(fg, NULL) : 0;
    BOOL attached = FALSE;
    if (fg_tid != 0 && fg_tid != cur_tid) {
        attached = AttachThreadInput(cur_tid, fg_tid, TRUE);
    }
    SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
    BringWindowToTop(hwnd);
    SetForegroundWindow(hwnd);
    SetActiveWindow(hwnd);
    SetFocus(hwnd);
    if (attached) {
        AttachThreadInput(cur_tid, fg_tid, FALSE);
    }
    if (GetForegroundWindow() != hwnd) {
        SwitchToThisWindow(hwnd, TRUE);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
    }
    return GetForegroundWindow() == hwnd ? 1 : 0;
}

int32_t vein_platform_win_send_vk(int32_t vk, int32_t extended, int32_t pressed) {
    if (vk <= 0 || vk > 0xFFFF) {
        return -1;
    }
    INPUT in;
    memset(&in, 0, sizeof(in));
    in.type = INPUT_KEYBOARD;
    in.ki.wVk = (WORD)vk;
    in.ki.wScan = (WORD)MapVirtualKeyW((UINT)vk, MAPVK_VK_TO_VSC);
    in.ki.dwFlags = (extended ? KEYEVENTF_EXTENDEDKEY : 0) | (pressed ? 0 : KEYEVENTF_KEYUP);
    in.ki.dwExtraInfo = VEIN_SENDINPUT_TAG;
    UINT sent = SendInput(1, &in, (int)sizeof(INPUT));
    return sent == 1 ? 0 : -1;
}

int32_t vein_platform_win_key_down(int32_t vk) {
    if (vk <= 0 || vk > 0xFFFF) {
        return 0;
    }
    return GetAsyncKeyState(vk) < 0 ? 1 : 0;
}

int32_t vein_platform_win_open_url(const char *url) {
    wchar_t wurl[4096];
    if (utf8_to_wide(url, wurl, 4096) < 0) {
        return -1;
    }
    INT_PTR rc = (INT_PTR)ShellExecuteW(NULL, L"open", wurl, NULL, NULL, SW_SHOWNORMAL);
    return rc > 32 ? 0 : -1;
}

int32_t vein_platform_win_exe_path(uint8_t *out_buf, size_t out_cap) {
    if (!out_buf || out_cap == 0) {
        return -1;
    }
    wchar_t wpath[4096];
    DWORD len = GetModuleFileNameW(NULL, wpath, 4096);
    if (len == 0 || len >= 4096) {
        return -1;
    }
    int n = WideCharToMultiByte(CP_UTF8, 0, wpath, (int)len, (char *)out_buf, (int)out_cap, NULL, NULL);
    return n > 0 ? (int32_t)n : -1;
}

int32_t vein_platform_win_register_chrome_host(const char *host_name, const char *manifest_path) {
    if (!host_name || !manifest_path) {
        return -1;
    }
    for (const char *p = host_name; *p != '\0'; p++) {
        char c = *p;
        int ok = (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') ||
                 c == '.' || c == '_' || c == '-';
        if (!ok) {
            return -1;
        }
    }
    wchar_t whost[256];
    wchar_t wmanifest[4096];
    if (utf8_to_wide(host_name, whost, 256) < 0 || utf8_to_wide(manifest_path, wmanifest, 4096) < 0) {
        return -1;
    }
    for (wchar_t *p = wmanifest; *p != L'\0'; p++) {
        if (*p == L'/') {
            *p = L'\\';
        }
    }
    const wchar_t *manifest_clean = wmanifest;
    if (wcsncmp(manifest_clean, L"\\\\?\\", 4) == 0) {
        manifest_clean += 4;
    }
    static const wchar_t *const keys[] = {
        L"Software\\Google\\Chrome\\NativeMessagingHosts",
        L"Software\\Chromium\\NativeMessagingHosts",
        L"Software\\Microsoft\\Edge\\NativeMessagingHosts",
        L"Software\\BraveSoftware\\Brave-Browser\\NativeMessagingHosts",
        L"Software\\Vivaldi\\NativeMessagingHosts",
    };
    DWORD byte_len = (DWORD)((wcslen(manifest_clean) + 1) * sizeof(wchar_t));
    int32_t written = 0;
    for (size_t i = 0; i < 5; i++) {
        wchar_t subkey[512];
        int sn = _snwprintf(subkey, 512, L"%ls\\%ls", keys[i], whost);
        if (sn <= 0 || sn >= 512) {
            continue;
        }
        HKEY hkey = NULL;
        if (RegCreateKeyExW(HKEY_CURRENT_USER, subkey, 0, NULL, REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, NULL, &hkey, NULL) == ERROR_SUCCESS) {
            if (RegSetValueExW(hkey, NULL, 0, REG_SZ, (const BYTE *)manifest_clean, byte_len) == ERROR_SUCCESS) {
                written++;
            }
            RegCloseKey(hkey);
        }
    }
    return written > 0 ? written : -1;
}

int32_t vein_platform_win_pipe_send(
    const char *pipe_name,
    const uint8_t *req,
    size_t req_len,
    uint8_t *out_buf,
    size_t out_cap
) {
    if (!pipe_name || !req || req_len == 0 || !out_buf || out_cap == 0) {
        return -1;
    }
    wchar_t wpipe[512];
    if (utf8_to_wide(pipe_name, wpipe, 512) < 0) {
        return -1;
    }
    if (!WaitNamedPipeW(wpipe, 500)) {
        return -1;
    }
    HANDLE h = CreateFileW(wpipe, GENERIC_READ | GENERIC_WRITE, 0, NULL, OPEN_EXISTING, 0, NULL);
    if (h == INVALID_HANDLE_VALUE) {
        return -1;
    }
    size_t off = 0;
    while (off < req_len) {
        DWORD chunk = (req_len - off) > 0x7fffffffu ? 0x7fffffffu : (DWORD)(req_len - off);
        DWORD put = 0;
        if (!WriteFile(h, req + off, chunk, &put, NULL) || put == 0) {
            CloseHandle(h);
            return -1;
        }
        off += (size_t)put;
    }
    DWORD got = 0;
    DWORD want = out_cap > 256 ? 256 : (DWORD)out_cap;
    if (!ReadFile(h, out_buf, want, &got, NULL)) {
        CloseHandle(h);
        return -1;
    }
    CloseHandle(h);
    return (int32_t)got;
}

typedef struct {
    HANDLE pipe;
    HANDLE ev;
    OVERLAPPED ov;
    bool pending;
    wchar_t name[512];
} WinPipeServer;

static bool pipe_rearm(WinPipeServer *srv) {
    if (!srv) {
        return false;
    }
    if (srv->pipe != INVALID_HANDLE_VALUE) {
        DisconnectNamedPipe(srv->pipe);
        CloseHandle(srv->pipe);
        srv->pipe = INVALID_HANDLE_VALUE;
    }
    ResetEvent(srv->ev);
    memset(&srv->ov, 0, sizeof(srv->ov));
    srv->ov.hEvent = srv->ev;
    srv->pending = false;

    HANDLE h = CreateNamedPipeW(
        srv->name,
        PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED,
        PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
        PIPE_UNLIMITED_INSTANCES,
        512,
        512,
        0,
        NULL
    );
    if (h == INVALID_HANDLE_VALUE) {
        return false;
    }
    srv->pipe = h;
    BOOL ok = ConnectNamedPipe(h, &srv->ov);
    if (ok) {
        srv->pending = false;
        SetEvent(srv->ev);
        return true;
    }
    DWORD err = GetLastError();
    if (err == ERROR_IO_PENDING) {
        srv->pending = true;
        return true;
    }
    if (err == ERROR_PIPE_CONNECTED) {
        srv->pending = false;
        SetEvent(srv->ev);
        return true;
    }
    CloseHandle(h);
    srv->pipe = INVALID_HANDLE_VALUE;
    return false;
}

int64_t vein_platform_win_pipe_server_open(const char *pipe_name) {
    if (!pipe_name) {
        return 0;
    }
    WinPipeServer *srv = (WinPipeServer *)calloc(1, sizeof(WinPipeServer));
    if (!srv) {
        return 0;
    }
    srv->pipe = INVALID_HANDLE_VALUE;
    if (utf8_to_wide(pipe_name, srv->name, 512) < 0) {
        free(srv);
        return 0;
    }
    srv->ev = CreateEventW(NULL, TRUE, FALSE, NULL);
    if (!srv->ev) {
        free(srv);
        return 0;
    }
    if (!pipe_rearm(srv)) {
        CloseHandle(srv->ev);
        free(srv);
        return 0;
    }
    return (int64_t)(intptr_t)srv;
}

static int is_ping_buf(const uint8_t *buf, size_t len) {
    while (len > 0 && (buf[len - 1] == '\n' || buf[len - 1] == '\r' || buf[len - 1] == ' ' || buf[len - 1] == '\t')) {
        len--;
    }
    return len == 4 && memcmp(buf, "ping", 4) == 0;
}

int32_t vein_platform_win_pipe_server_poll(int64_t handle, uint8_t *out_buf, size_t out_cap) {
    if (handle == 0 || !out_buf || out_cap == 0) {
        return -1;
    }
    WinPipeServer *srv = (WinPipeServer *)(intptr_t)handle;
    if (srv->pipe == INVALID_HANDLE_VALUE) {
        return pipe_rearm(srv) ? 0 : -1;
    }
    if (WaitForSingleObject(srv->ev, 0) != WAIT_OBJECT_0) {
        return 0;
    }
    if (srv->pending) {
        DWORD dummy = 0;
        if (!GetOverlappedResult(srv->pipe, &srv->ov, &dummy, FALSE)) {
            (void)pipe_rearm(srv);
            return 0;
        }
        srv->pending = false;
    }

    // Drain one command message and reply synchronously.
    DWORD want = out_cap > 256 ? 256 : (DWORD)out_cap;
    DWORD got = 0;
    OVERLAPPED rov;
    memset(&rov, 0, sizeof(rov));
    HANDLE rev = CreateEventW(NULL, TRUE, FALSE, NULL);
    int32_t rc = 0;
    if (rev) {
        rov.hEvent = rev;
        BOOL rok = ReadFile(srv->pipe, out_buf, want, &got, &rov);
        if (!rok && GetLastError() == ERROR_IO_PENDING) {
            if (WaitForSingleObject(rev, 500) == WAIT_OBJECT_0) {
                rok = GetOverlappedResult(srv->pipe, &rov, &got, FALSE);
            } else {
                CancelIoEx(srv->pipe, &rov);
                (void)GetOverlappedResult(srv->pipe, &rov, &got, TRUE);
                rok = FALSE;
            }
        }
        if (rok && got > 0) {
            const char *reply = is_ping_buf(out_buf, got) ? "pong\n" : "ok\n";
            DWORD rlen = (DWORD)strlen(reply);
            DWORD put = 0;
            OVERLAPPED wov;
            memset(&wov, 0, sizeof(wov));
            wov.hEvent = rev;
            ResetEvent(rev);
            BOOL wok = WriteFile(srv->pipe, reply, rlen, &put, &wov);
            if (!wok && GetLastError() == ERROR_IO_PENDING) {
                if (WaitForSingleObject(rev, 500) == WAIT_OBJECT_0) {
                    (void)GetOverlappedResult(srv->pipe, &wov, &put, FALSE);
                } else {
                    CancelIoEx(srv->pipe, &wov);
                    (void)GetOverlappedResult(srv->pipe, &wov, &put, TRUE);
                }
            }
            FlushFileBuffers(srv->pipe);
            rc = (int32_t)got;
        }
        CloseHandle(rev);
    }
    (void)pipe_rearm(srv);
    return rc;
}

void vein_platform_win_pipe_server_close(int64_t handle) {
    if (handle == 0) {
        return;
    }
    WinPipeServer *srv = (WinPipeServer *)(intptr_t)handle;
    if (srv->pipe != INVALID_HANDLE_VALUE) {
        if (srv->pending) {
            CancelIoEx(srv->pipe, &srv->ov);
        }
        DisconnectNamedPipe(srv->pipe);
        CloseHandle(srv->pipe);
    }
    if (srv->ev) {
        CloseHandle(srv->ev);
    }
    free(srv);
}

// ---------------------------------------------------------------------------
// Win32 System Tray (Shell_NotifyIconW on a dedicated message-only thread)
// ---------------------------------------------------------------------------

#define TRAY_MSG_CALLBACK (WM_APP + 1)
#define TRAY_MSG_UPDATE   (WM_APP + 2)
#define TRAY_MSG_NOTIFY   (WM_APP + 3)
#define TRAY_CMD_PRICE    1001
#define TRAY_CMD_SEARCH   1002
#define TRAY_CMD_TOGGLE   1003
#define TRAY_CMD_SETTINGS 1004
#define TRAY_CMD_QUIT     1005

typedef struct WinTray {
    HANDLE thread;
    HANDLE ready_ev;
    HWND hwnd;
    HICON icon;
    CRITICAL_SECTION cs;
    char league[160];
    char tooltip[256];
    char notify_title[64];
    char notify_body[256];
    uint8_t queue[32];
    size_t head;
    size_t tail;
    int started;
    NOTIFYICONDATAW nid;
} WinTray;

static void win_tray_push(WinTray *t, uint8_t code) {
    EnterCriticalSection(&t->cs);
    size_t next = (t->tail + 1u) % 32u;
    if (next != t->head) {
        t->queue[t->tail] = code;
        t->tail = next;
    }
    LeaveCriticalSection(&t->cs);
}

static double vein_dist_to_seg(double px, double py, double ax, double ay, double bx, double by) {
    double vx = bx - ax;
    double vy = by - ay;
    double wx = px - ax;
    double wy = py - ay;
    double len2 = vx * vx + vy * vy;
    double t = len2 > 0.0 ? (wx * vx + wy * vy) / len2 : 0.0;
    if (t < 0.0) t = 0.0;
    if (t > 1.0) t = 1.0;
    double dx = px - (ax + t * vx);
    double dy = py - (ay + t * vy);
    return sqrt(dx * dx + dy * dy);
}

static uint32_t vein_clamp_u32(double v) {
    if (v <= 0.0) return 0;
    if (v >= 255.0) return 255;
    return (uint32_t)(v + 0.5);
}

static HICON win_tray_create_icon(void) {
    const int size = 32;
    BITMAPV5HEADER bi;
    memset(&bi, 0, sizeof(bi));
    bi.bV5Size = sizeof(bi);
    bi.bV5Width = size;
    bi.bV5Height = -size;
    bi.bV5Planes = 1;
    bi.bV5BitCount = 32;
    bi.bV5Compression = BI_BITFIELDS;
    bi.bV5RedMask   = 0x00FF0000;
    bi.bV5GreenMask = 0x0000FF00;
    bi.bV5BlueMask  = 0x000000FF;
    bi.bV5AlphaMask = 0xFF000000;

    void *bits = NULL;
    HDC hdc = GetDC(NULL);
    HBITMAP color_bmp = CreateDIBSection(hdc, (BITMAPINFO *)&bi, DIB_RGB_COLORS, &bits, NULL, 0);
    ReleaseDC(NULL, hdc);
    if (!color_bmp || !bits) {
        if (color_bmp) DeleteObject(color_bmp);
        return NULL;
    }

    uint32_t *px_buf = (uint32_t *)bits;
    double s = (double)size;
    double half = s * 0.5;
    double rad = s * 0.22;
    double inner_h = half - s * 0.05;
    double ax = s * 0.24, ay = s * 0.25;
    double mx = s * 0.50, my = s * 0.77;
    double bx = s * 0.76, by = s * 0.25;
    for (int y = 0; y < size; y++) {
        for (int x = 0; x < size; x++) {
            double px = (double)x + 0.5;
            double py = (double)y + 0.5;
            double qx = fabs(px - half) - (inner_h - rad);
            double qy = fabs(py - half) - (inner_h - rad);
            double ox = qx > 0.0 ? qx : 0.0;
            double oy = qy > 0.0 ? qy : 0.0;
            double inside_max = qx > qy ? qx : qy;
            double box_d = sqrt(ox * ox + oy * oy) + (inside_max < 0.0 ? inside_max : 0.0) - rad;
            double alpha = 0.5 - box_d;
            if (alpha < 0.0) alpha = 0.0;
            if (alpha > 1.0) alpha = 1.0;

            double r = 18.0, g = 11.0, b = 14.0;
            if (box_d > -s * 0.075) {
                double edge_t = (box_d + s * 0.075) / (s * 0.075);
                if (edge_t < 0.0) edge_t = 0.0;
                if (edge_t > 1.0) edge_t = 1.0;
                r = r * (1.0 - edge_t) + 110.0 * edge_t;
                g = g * (1.0 - edge_t) + 20.0 * edge_t;
                b = b * (1.0 - edge_t) + 32.0 * edge_t;
            }
            double d1 = vein_dist_to_seg(px, py, ax, ay, mx, my);
            double d2 = vein_dist_to_seg(px, py, bx, by, mx, my);
            double d = d1 < d2 ? d1 : d2;
            double norm = d / s;
            double aura = exp(-(norm * norm) / (0.115 * 0.115));
            double body = 1.0 - (norm - 0.050) / 0.030;
            if (body < 0.0) body = 0.0;
            if (body > 1.0) body = 1.0;
            double core = 1.0 - (norm - 0.014) / 0.024;
            if (core < 0.0) core = 0.0;
            if (core > 1.0) core = 1.0;

            r = r + 140.0 * aura * 0.55;
            g = g + 16.0 * aura * 0.35;
            b = b + 28.0 * aura * 0.40;
            r = r * (1.0 - body) + 229.0 * body;
            g = g * (1.0 - body) + 35.0 * body;
            b = b * (1.0 - body) + 56.0 * body;
            r = r * (1.0 - core) + 255.0 * core;
            g = g * (1.0 - core) + 122.0 * core;
            b = b * (1.0 - core) + 134.0 * core;

            uint32_t au = vein_clamp_u32(alpha * 255.0);
            uint32_t ru = vein_clamp_u32(r);
            uint32_t gu = vein_clamp_u32(g);
            uint32_t bu = vein_clamp_u32(b);
            px_buf[y * size + x] = (au << 24) | (ru << 16) | (gu << 8) | bu;
        }
    }

    HBITMAP mask_bmp = CreateBitmap(size, size, 1, 1, NULL);
    ICONINFO ii;
    memset(&ii, 0, sizeof(ii));
    ii.fIcon = TRUE;
    ii.hbmColor = color_bmp;
    ii.hbmMask = mask_bmp;
    HICON icon = CreateIconIndirect(&ii);
    if (mask_bmp) DeleteObject(mask_bmp);
    DeleteObject(color_bmp);
    return icon;
}

static void win_tray_show_menu(WinTray *t, HWND hwnd) {
    char league_utf8[160];
    EnterCriticalSection(&t->cs);
    snprintf(league_utf8, sizeof(league_utf8), "%s", t->league);
    LeaveCriticalSection(&t->cs);

    WCHAR league_line[200];
    WCHAR league_w[160];
    if (utf8_to_wide(league_utf8, league_w, 160) < 0) {
        wcscpy(league_w, L"Standard");
    }
    _snwprintf(league_line, 200, L"League: %s", league_w);
    league_line[199] = L'\0';

    HMENU menu = CreatePopupMenu();
    if (!menu) return;
    AppendMenuW(menu, MF_STRING, TRAY_CMD_PRICE, L"Price Check");
    AppendMenuW(menu, MF_STRING, TRAY_CMD_SEARCH, L"Economy Search");
    AppendMenuW(menu, MF_STRING, TRAY_CMD_TOGGLE, L"Toggle Overlay");
    AppendMenuW(menu, MF_SEPARATOR, 0, NULL);
    AppendMenuW(menu, MF_STRING | MF_GRAYED | MF_DISABLED, 0, league_line);
    AppendMenuW(menu, MF_STRING, TRAY_CMD_SETTINGS, L"Settings...");
    AppendMenuW(menu, MF_SEPARATOR, 0, NULL);
    AppendMenuW(menu, MF_STRING, TRAY_CMD_QUIT, L"Quit Vein");

    POINT pt;
    GetCursorPos(&pt);
    SetForegroundWindow(hwnd);
    UINT cmd = (UINT)TrackPopupMenuEx(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, pt.x, pt.y, hwnd, NULL);
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(menu);

    switch (cmd) {
        case TRAY_CMD_PRICE:    win_tray_push(t, 2); break;
        case TRAY_CMD_SEARCH:   win_tray_push(t, 3); break;
        case TRAY_CMD_TOGGLE:   win_tray_push(t, 4); break;
        case TRAY_CMD_SETTINGS: win_tray_push(t, 5); break;
        case TRAY_CMD_QUIT:     win_tray_push(t, 6); break;
        default: break;
    }
}

static LRESULT CALLBACK win_tray_wndproc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    WinTray *t = (WinTray *)GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    if (msg == WM_CREATE) {
        CREATESTRUCTW *cs = (CREATESTRUCTW *)lp;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, (LONG_PTR)cs->lpCreateParams);
        return 0;
    }
    if (!t) {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    if (msg == TRAY_MSG_CALLBACK) {
        UINT ev = LOWORD(lp);
        if (ev == WM_LBUTTONUP || ev == WM_LBUTTONDBLCLK) {
            win_tray_push(t, 1);
        } else if (ev == WM_RBUTTONUP || ev == WM_CONTEXTMENU) {
            win_tray_show_menu(t, hwnd);
        }
        return 0;
    }
    if (msg == TRAY_MSG_UPDATE) {
        char tip_utf8[256];
        EnterCriticalSection(&t->cs);
        snprintf(tip_utf8, sizeof(tip_utf8), "%s", t->tooltip);
        LeaveCriticalSection(&t->cs);
        if (utf8_to_wide(tip_utf8, t->nid.szTip, 128) >= 0) {
            t->nid.uFlags = NIF_TIP;
            Shell_NotifyIconW(NIM_MODIFY, &t->nid);
        }
        return 0;
    }
    if (msg == TRAY_MSG_NOTIFY) {
        char title_utf8[64];
        char body_utf8[256];
        EnterCriticalSection(&t->cs);
        snprintf(title_utf8, sizeof(title_utf8), "%s", t->notify_title);
        snprintf(body_utf8, sizeof(body_utf8), "%s", t->notify_body);
        LeaveCriticalSection(&t->cs);
        NOTIFYICONDATAW nid;
        memset(&nid, 0, sizeof(nid));
        nid.cbSize = sizeof(nid);
        nid.hWnd = t->hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_INFO;
        nid.dwInfoFlags = NIIF_INFO;
        nid.uTimeout = 2500;
        if (utf8_to_wide(title_utf8, nid.szInfoTitle, 64) < 0) {
            wcscpy(nid.szInfoTitle, L"Vein");
        }
        if (utf8_to_wide(body_utf8, nid.szInfo, 256) < 0) {
            nid.szInfo[0] = L'\0';
        }
        Shell_NotifyIconW(NIM_MODIFY, &nid);
        return 0;
    }
    if (msg == WM_CLOSE) {
        Shell_NotifyIconW(NIM_DELETE, &t->nid);
        DestroyWindow(hwnd);
        return 0;
    }
    if (msg == WM_DESTROY) {
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcW(hwnd, msg, wp, lp);
}

static DWORD WINAPI win_tray_thread(LPVOID param) {
    WinTray *t = (WinTray *)param;
    static const WCHAR *CLS = L"VeinTrayWndClass";
    WNDCLASSW wc;
    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = win_tray_wndproc;
    wc.hInstance = GetModuleHandleW(NULL);
    wc.lpszClassName = CLS;
    RegisterClassW(&wc);

    t->hwnd = CreateWindowExW(0, CLS, L"vein_tray", 0, 0, 0, 0, 0, HWND_MESSAGE, NULL, wc.hInstance, t);
    if (!t->hwnd) {
        SetEvent(t->ready_ev);
        return 1;
    }
    t->icon = win_tray_create_icon();
    memset(&t->nid, 0, sizeof(t->nid));
    t->nid.cbSize = sizeof(t->nid);
    t->nid.hWnd = t->hwnd;
    t->nid.uID = 1;
    t->nid.uFlags = NIF_MESSAGE | NIF_TIP | (t->icon ? NIF_ICON : 0);
    t->nid.uCallbackMessage = TRAY_MSG_CALLBACK;
    t->nid.hIcon = t->icon;
    EnterCriticalSection(&t->cs);
    if (utf8_to_wide(t->tooltip, t->nid.szTip, 128) < 0) {
        wcscpy(t->nid.szTip, L"Vein");
    }
    LeaveCriticalSection(&t->cs);

    if (Shell_NotifyIconW(NIM_ADD, &t->nid)) {
        t->started = 1;
    }
    SetEvent(t->ready_ev);
    if (!t->started) {
        DestroyWindow(t->hwnd);
        if (t->icon) { DestroyIcon(t->icon); t->icon = NULL; }
        return 1;
    }

    MSG msg;
    while (GetMessageW(&msg, NULL, 0, 0) > 0) {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    if (t->icon) { DestroyIcon(t->icon); t->icon = NULL; }
    return 0;
}

int64_t vein_platform_win_tray_start(const char *league, const char *tooltip) {
    WinTray *t = (WinTray *)calloc(1, sizeof(WinTray));
    if (!t) return 0;
    InitializeCriticalSection(&t->cs);
    snprintf(t->league, sizeof(t->league), "%s", league && league[0] ? league : "Standard");
    snprintf(t->tooltip, sizeof(t->tooltip), "%s", tooltip && tooltip[0] ? tooltip : "Vein");
    t->ready_ev = CreateEventW(NULL, TRUE, FALSE, NULL);
    if (!t->ready_ev) {
        DeleteCriticalSection(&t->cs);
        free(t);
        return 0;
    }
    t->thread = CreateThread(NULL, 0, win_tray_thread, t, 0, NULL);
    if (!t->thread) {
        CloseHandle(t->ready_ev);
        DeleteCriticalSection(&t->cs);
        free(t);
        return 0;
    }
    WaitForSingleObject(t->ready_ev, 5000);
    CloseHandle(t->ready_ev);
    t->ready_ev = NULL;
    if (!t->started) {
        DWORD wr = WaitForSingleObject(t->thread, 5000);
        CloseHandle(t->thread);
        if (wr == WAIT_OBJECT_0) {
            DeleteCriticalSection(&t->cs);
            free(t);
        }
        return 0;
    }
    return (int64_t)(intptr_t)t;
}

int32_t vein_platform_win_tray_poll(int64_t handle) {
    if (handle == 0) return 0;
    WinTray *t = (WinTray *)(intptr_t)handle;
    int32_t code = 0;
    EnterCriticalSection(&t->cs);
    if (t->head != t->tail) {
        code = (int32_t)t->queue[t->head];
        t->head = (t->head + 1u) % 32u;
    }
    LeaveCriticalSection(&t->cs);
    return code;
}

void vein_platform_win_tray_update(int64_t handle, const char *league, const char *tooltip) {
    if (handle == 0) return;
    WinTray *t = (WinTray *)(intptr_t)handle;
    EnterCriticalSection(&t->cs);
    if (league && league[0]) snprintf(t->league, sizeof(t->league), "%s", league);
    if (tooltip && tooltip[0]) snprintf(t->tooltip, sizeof(t->tooltip), "%s", tooltip);
    LeaveCriticalSection(&t->cs);
    if (t->hwnd) {
        PostMessageW(t->hwnd, TRAY_MSG_UPDATE, 0, 0);
    }
}

void vein_platform_win_tray_close(int64_t handle) {
    if (handle == 0) return;
    WinTray *t = (WinTray *)(intptr_t)handle;
    if (t->hwnd) {
        PostMessageW(t->hwnd, WM_CLOSE, 0, 0);
    }
    if (t->thread) {
        DWORD wr = WaitForSingleObject(t->thread, 5000);
        CloseHandle(t->thread);
        if (wr != WAIT_OBJECT_0) {
            return;
        }
    }
    DeleteCriticalSection(&t->cs);
    free(t);
}

int32_t vein_platform_win_notify(int64_t handle, const char *title, const char *body) {
    if (handle == 0) return 0;
    WinTray *t = (WinTray *)(intptr_t)handle;
    if (!t->hwnd) return 0;
    EnterCriticalSection(&t->cs);
    snprintf(t->notify_title, sizeof(t->notify_title), "%s", title && title[0] ? title : "Vein");
    snprintf(t->notify_body, sizeof(t->notify_body), "%s", body ? body : "");
    LeaveCriticalSection(&t->cs);
    return PostMessageW(t->hwnd, TRAY_MSG_NOTIFY, 0, 0) ? 1 : 0;
}

// --- LinuxNative tray stubs on Windows ---
int64_t vein_platform_linux_tray_start(const char *league, const char *tooltip) {
    (void)league; (void)tooltip; return 0;
}
int32_t vein_platform_linux_tray_fd(int64_t handle) { (void)handle; return -1; }
int32_t vein_platform_linux_tray_poll(int64_t handle) { (void)handle; return 0; }
void vein_platform_linux_tray_update(int64_t handle, const char *league, const char *tooltip) {
    (void)handle; (void)league; (void)tooltip;
}
void vein_platform_linux_tray_close(int64_t handle) { (void)handle; }
int32_t vein_platform_linux_notify(const char *summary, const char *body, int32_t timeout_ms) {
    (void)summary; (void)body; (void)timeout_ms; return 0;
}

// --- Win32 clipboard helpers ---

// Remote clipboard listeners (e.g. rdpclip.exe) and PoE 2 briefly hold OpenClipboard;
// retry instead of failing immediately on fast Ctrl+D presses.
static BOOL win_open_clipboard_retry(void) {
    for (int attempt = 0; attempt < 20; attempt++) {
        if (OpenClipboard(NULL)) {
            return TRUE;
        }
        Sleep(5);
    }
    return FALSE;
}

int32_t vein_platform_win_clip_write(const uint8_t *data, size_t len) {
    if ((!data && len > 0) || len > (size_t)INT_MAX) return -1;
    int wlen = 1;
    if (len > 0) {
        int needed = MultiByteToWideChar(CP_UTF8, 0, (const char *)data, (int)len, NULL, 0);
        if (needed <= 0) return -1;
        wlen = needed + 1;
    }
    HGLOBAL mem = GlobalAlloc(GMEM_MOVEABLE, (size_t)wlen * sizeof(wchar_t));
    if (!mem) return -1;
    wchar_t *dst = (wchar_t *)GlobalLock(mem);
    if (!dst) {
        GlobalFree(mem);
        return -1;
    }
    if (len == 0) {
        dst[0] = L'\0';
    } else {
        int written = MultiByteToWideChar(CP_UTF8, 0, (const char *)data, (int)len, dst, wlen - 1);
        dst[written > 0 ? written : 0] = L'\0';
    }
    GlobalUnlock(mem);
    if (!win_open_clipboard_retry()) {
        GlobalFree(mem);
        return -1;
    }
    EmptyClipboard();
    if (!SetClipboardData(CF_UNICODETEXT, mem)) {
        CloseClipboard();
        GlobalFree(mem);
        return -1;
    }
    CloseClipboard();
    return 0;
}

int32_t vein_platform_win_clip_read(uint8_t *out_buf, size_t out_cap) {
    if (!out_buf || out_cap == 0 || out_cap > (size_t)INT_MAX) return -1;
    if (!win_open_clipboard_retry()) return -1;
    HANDLE h = GetClipboardData(CF_UNICODETEXT);
    if (!h) {
        CloseClipboard();
        return 0;
    }
    const wchar_t *src = (const wchar_t *)GlobalLock(h);
    if (!src) {
        CloseClipboard();
        return 0;
    }
    int needed = WideCharToMultiByte(CP_UTF8, 0, src, -1, NULL, 0, NULL, NULL);
    int32_t rc = 0;
    if (needed > 1) {
        if ((size_t)needed > out_cap) {
            rc = -1;
        } else {
            int written = WideCharToMultiByte(CP_UTF8, 0, src, -1, (char *)out_buf, (int)out_cap, NULL, NULL);
            rc = written > 1 ? (int32_t)(written - 1) : -1;
        }
    }
    GlobalUnlock(h);
    CloseClipboard();
    return rc;
}

int32_t vein_platform_linux_clip_write(const uint8_t *data, size_t len, const char *x11_display) {
    (void)data; (void)len; (void)x11_display; return -1;
}
int32_t vein_platform_linux_clip_read(uint8_t *out_buf, size_t out_cap, const char *x11_display) {
    (void)out_buf; (void)out_cap; (void)x11_display; return -1;
}

int32_t vein_platform_win_prefers_reduced_motion(void) {
    BOOL anim = TRUE;
    if (!SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &anim, 0)) {
        return 0;
    }
    return anim ? 0 : 1;
}

int32_t vein_platform_win_cleanup_old_exe(const char *target_exe) {
    if (!target_exe || target_exe[0] == '\0') {
        return 0;
    }
    wchar_t wtarget[4096];
    if (utf8_to_wide(target_exe, wtarget, 4096) < 0) {
        return 0;
    }
    wchar_t wold[4104];
    int n = _snwprintf(wold, 4104, L"%ls.old", wtarget);
    if (n > 0 && n < 4104) {
        (void)DeleteFileW(wold);
    }
    return 0;
}

int32_t vein_platform_win_apply_update_and_restart(const char *staged_path, const char *target_exe, int32_t is_installer) {
    if (!staged_path || !target_exe || staged_path[0] == '\0' || target_exe[0] == '\0') {
        return -1;
    }
    wchar_t wstaged[4096];
    wchar_t wtarget[4096];
    if (utf8_to_wide(staged_path, wstaged, 4096) < 0 || utf8_to_wide(target_exe, wtarget, 4096) < 0) {
        return -1;
    }
    if (is_installer != 0) {
        wchar_t wcmd[4200];
        int cn = _snwprintf(wcmd, 4200, L"\"%ls\" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART", wstaged);
        STARTUPINFOW si;
        PROCESS_INFORMATION pi;
        memset(&si, 0, sizeof(si));
        si.cb = sizeof(si);
        memset(&pi, 0, sizeof(pi));
        if (cn > 0 && cn < 4200 && CreateProcessW(wstaged, wcmd, NULL, NULL, FALSE, CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS, NULL, NULL, &si, &pi)) {
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
            return 0;
        }
        INT_PTR rc = (INT_PTR)ShellExecuteW(NULL, L"open", wstaged, L"/VERYSILENT /SUPPRESSMSGBOXES /NORESTART", NULL, SW_SHOWNORMAL);
        return rc > 32 ? 0 : -1;
    }
    wchar_t wold[4104];
    int n = _snwprintf(wold, 4104, L"%ls.old", wtarget);
    if (n <= 0 || n >= 4104) {
        return -1;
    }
    (void)DeleteFileW(wold);
    if (!MoveFileExW(wtarget, wold, MOVEFILE_REPLACE_EXISTING)) {
        return -1;
    }
    if (!CopyFileW(wstaged, wtarget, FALSE)) {
        (void)MoveFileExW(wold, wtarget, MOVEFILE_REPLACE_EXISTING);
        return -1;
    }
    STARTUPINFOW si;
    PROCESS_INFORMATION pi;
    memset(&si, 0, sizeof(si));
    si.cb = sizeof(si);
    memset(&pi, 0, sizeof(pi));
    if (!CreateProcessW(wtarget, NULL, NULL, NULL, FALSE, CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS, NULL, NULL, &si, &pi)) {
        (void)MoveFileExW(wold, wtarget, MOVEFILE_REPLACE_EXISTING);
        return -1;
    }
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    (void)DeleteFileW(wstaged);
    return 0;
}

int32_t vein_platform_linux_open_url(const char *url) {
    (void)url; return -1;
}
int32_t vein_platform_linux_prefers_reduced_motion(void) { return 0; }
int32_t vein_platform_linux_apply_update_and_restart(const char *staged_path, const char *target_path) {
    (void)staged_path; (void)target_path; return -1;
}

// --- Dynamic XInput gamepad polling (no xinput link-time dependency) ---

typedef struct {
    uint16_t wButtons;
    uint8_t  bLeftTrigger;
    uint8_t  bRightTrigger;
    int16_t  sThumbLX;
    int16_t  sThumbLY;
    int16_t  sThumbRX;
    int16_t  sThumbRY;
} VeinXInputGamepad;

typedef struct {
    uint32_t          dwPacketNumber;
    VeinXInputGamepad Gamepad;
} VeinXInputState;

typedef DWORD (WINAPI *VeinXInputGetStateFn)(DWORD dwUserIndex, VeinXInputState *pState);

typedef struct {
    int                  loaded;
    VeinXInputGetStateFn get_state;
    uint32_t             last_packet[4];
    uint8_t              connected[4];
    uint64_t             last_probe_ms[4];
} VeinXInputCtx;

static VeinXInputCtx g_xinput = { 0 };

static VeinXInputGetStateFn vein_load_xinput(void) {
    if (g_xinput.loaded) {
        return g_xinput.get_state;
    }
    g_xinput.loaded = 1;
    HMODULE mod = LoadLibraryW(L"xinput1_4.dll");
    if (!mod) {
        mod = LoadLibraryW(L"xinput9_1_0.dll");
    }
    if (!mod) {
        return NULL;
    }
    g_xinput.get_state = (VeinXInputGetStateFn)(void *)GetProcAddress(mod, "XInputGetState");
    return g_xinput.get_state;
}

// Polls XInput slots 0..3 with dwPacketNumber skip and 1000ms absent-slot throttle.
// Returns 1 when a slot reported a new state, 0 otherwise.
int32_t vein_platform_win_gamepad_poll(
    uint64_t now_ms,
    int32_t *out_slot,
    int32_t *out_buttons,
    int32_t *out_lt,
    int32_t *out_rt,
    int32_t *out_lx,
    int32_t *out_ly,
    int32_t *out_rx,
    int32_t *out_ry
) {
    if (!out_slot || !out_buttons || !out_lt || !out_rt || !out_lx || !out_ly || !out_rx || !out_ry) {
        return 0;
    }
    VeinXInputGetStateFn get_state = vein_load_xinput();
    if (!get_state) {
        return 0;
    }
    uint64_t tick = now_ms > 0uLL ? now_ms : (uint64_t)GetTickCount64();
    for (DWORD slot = 0; slot < 4; slot++) {
        if (!g_xinput.connected[slot] && g_xinput.last_probe_ms[slot] != 0uLL &&
            tick >= g_xinput.last_probe_ms[slot] && (tick - g_xinput.last_probe_ms[slot]) < 1000uLL) {
            continue;
        }
        g_xinput.last_probe_ms[slot] = tick;
        VeinXInputState st;
        memset(&st, 0, sizeof(st));
        DWORD res = get_state(slot, &st);
        if (res != ERROR_SUCCESS) {
            if (g_xinput.connected[slot]) {
                g_xinput.connected[slot] = 0u;
                g_xinput.last_packet[slot] = 0u;
                *out_slot = (int32_t)slot;
                *out_buttons = 0;
                *out_lt = 0;
                *out_rt = 0;
                *out_lx = 0;
                *out_ly = 0;
                *out_rx = 0;
                *out_ry = 0;
                return 1;
            }
            continue;
        }
        if (g_xinput.connected[slot] && st.dwPacketNumber == g_xinput.last_packet[slot]) {
            continue;
        }
        g_xinput.connected[slot] = 1u;
        g_xinput.last_packet[slot] = st.dwPacketNumber;
        *out_slot = (int32_t)slot;
        *out_buttons = (int32_t)st.Gamepad.wButtons;
        *out_lt = (int32_t)st.Gamepad.bLeftTrigger;
        *out_rt = (int32_t)st.Gamepad.bRightTrigger;
        *out_lx = (int32_t)st.Gamepad.sThumbLX;
        *out_ly = (int32_t)st.Gamepad.sThumbLY;
        *out_rx = (int32_t)st.Gamepad.sThumbRX;
        *out_ry = (int32_t)st.Gamepad.sThumbRY;
        return 1;
    }
    return 0;
}

// Finds the executable directory of a live Path of Exile 2 process on Windows.
int32_t vein_platform_win_poe2_exe_dir(uint8_t *out_buf, size_t out_cap) {
    if (!out_buf || out_cap == 0) {
        return -1;
    }
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if (snap == INVALID_HANDLE_VALUE) {
        return -1;
    }
    PROCESSENTRY32W pe;
    memset(&pe, 0, sizeof(pe));
    pe.dwSize = sizeof(pe);
    int32_t found = -1;
    if (Process32FirstW(snap, &pe)) {
        do {
            char name[512];
            int nlen = WideCharToMultiByte(CP_UTF8, 0, pe.szExeFile, -1, name, sizeof(name), NULL, NULL);
            if (nlen <= 0 || !ascii_contains_icase(name, "pathofexile")) {
                continue;
            }
            HANDLE proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pe.th32ProcessID);
            if (!proc) {
                continue;
            }
            wchar_t wpath[4096];
            DWORD sz = 4096;
            if (QueryFullProcessImageNameW(proc, 0, wpath, &sz) && sz > 0) {
                wchar_t *last_sep = NULL;
                for (DWORD i = 0; i < sz; i++) {
                    if (wpath[i] == L'\\' || wpath[i] == L'/') {
                        last_sep = &wpath[i];
                    }
                }
                if (last_sep) {
                    *last_sep = L'\0';
                    int utf8_len = WideCharToMultiByte(CP_UTF8, 0, wpath, -1, (char *)out_buf, (int)out_cap, NULL, NULL);
                    if (utf8_len > 1) {
                        found = (int32_t)(utf8_len - 1);
                    }
                }
            }
            CloseHandle(proc);
            if (found > 0) {
                break;
            }
        } while (Process32NextW(snap, &pe));
    }
    CloseHandle(snap);
    return found;
}

#endif
