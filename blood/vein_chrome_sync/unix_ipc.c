#ifdef _WIN32

#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#include <fcntl.h>
#include <io.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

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

int vein_fs_mkdir_private(const char *path) {
    wchar_t wpath[4096];
    if (utf8_to_wide(path, wpath, 4096) < 0) {
        return -1;
    }
    return ensure_private_dir_w(wpath);
}

int vein_fs_read_private(const char *path, uint8_t *out_buf, size_t max_len) {
    if (!path || !out_buf || max_len == 0) {
        return -1;
    }
    wchar_t wpath[4096];
    if (utf8_to_wide(path, wpath, 4096) < 0) {
        return -1;
    }
    HANDLE h = CreateFileW(
        wpath,
        GENERIC_READ,
        FILE_SHARE_READ,
        NULL,
        OPEN_EXISTING,
        FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT,
        NULL
    );
    if (h == INVALID_HANDLE_VALUE) {
        DWORD err = GetLastError();
        if (err == ERROR_FILE_NOT_FOUND || err == ERROR_PATH_NOT_FOUND) {
            return 0;
        }
        return -1;
    }
    BY_HANDLE_FILE_INFORMATION info;
    if (!GetFileInformationByHandle(h, &info) ||
        (info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)) != 0) {
        CloseHandle(h);
        return -1;
    }
    size_t total = 0;
    while (total < max_len) {
        size_t remain = max_len - total;
        DWORD want = remain > 0x7fffffffu ? 0x7fffffffu : (DWORD)remain;
        DWORD got = 0;
        if (!ReadFile(h, out_buf + total, want, &got, NULL)) {
            CloseHandle(h);
            return -1;
        }
        if (got == 0) {
            break;
        }
        total += (size_t)got;
    }
    if (total == max_len) {
        uint8_t extra = 0;
        DWORD got = 0;
        if (ReadFile(h, &extra, 1, &got, NULL) && got > 0) {
            CloseHandle(h);
            return -2;
        }
    }
    CloseHandle(h);
    return (int)total;
}

int vein_fs_write_atomic_private(const char *dir_path, const char *file_path, const uint8_t *data, size_t data_len) {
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
    int n = _snwprintf(wtmp, 4096, L"%ls\\.credentials.tmp.%lu", wdir, (unsigned long)GetCurrentProcessId());
    if (n <= 0 || n >= 4096) {
        return -1;
    }
    HANDLE h = CreateFileW(
        wtmp,
        GENERIC_WRITE,
        0,
        NULL,
        CREATE_ALWAYS,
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
        if (!WriteFile(h, data + off, chunk, &put, NULL)) {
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

int vein_unix_send(const char *sock_path, const uint8_t *payload, size_t payload_len) {
    (void)sock_path;
    if (!payload || payload_len == 0) {
        return -1;
    }
    const wchar_t *pipe_name = L"\\\\.\\pipe\\vein_ipc";
    if (!WaitNamedPipeW(pipe_name, 500)) {
        return -1;
    }
    HANDLE h = CreateFileW(pipe_name, GENERIC_READ | GENERIC_WRITE, 0, NULL, OPEN_EXISTING, 0, NULL);
    if (h == INVALID_HANDLE_VALUE) {
        return -1;
    }
    size_t off = 0;
    while (off < payload_len) {
        DWORD chunk = (payload_len - off) > 0x7fffffffu ? 0x7fffffffu : (DWORD)(payload_len - off);
        DWORD put = 0;
        if (!WriteFile(h, payload + off, chunk, &put, NULL)) {
            CloseHandle(h);
            return -1;
        }
        off += (size_t)put;
    }
    uint8_t reply[256];
    DWORD got = 0;
    BOOL ok = ReadFile(h, reply, sizeof(reply), &got, NULL);
    CloseHandle(h);
    return ok ? 0 : -1;
}

void vein_stdio_set_binary(void) {
    (void)_setmode(_fileno(stdin), _O_BINARY);
    (void)_setmode(_fileno(stdout), _O_BINARY);
}

#else

void vein_stdio_set_binary(void) {}

#define _POSIX_C_SOURCE 200809L
#include <errno.h>
#include <fcntl.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <sys/un.h>
#include <unistd.h>

static int ensure_private_dir(const char *path) {
    char buf[4096];
    size_t len = strlen(path);
    if (len == 0 || len >= sizeof(buf)) {
        return -1;
    }
    memcpy(buf, path, len + 1);
    for (size_t i = 1; i < len; i++) {
        if (buf[i] == '/') {
            buf[i] = '\0';
            if (mkdir(buf, 0700) != 0 && errno != EEXIST) {
                return -1;
            }
            buf[i] = '/';
        }
    }
    if (mkdir(buf, 0700) != 0 && errno != EEXIST) {
        return -1;
    }
    if (chmod(buf, 0700) != 0) {
        return -1;
    }
    return 0;
}

int vein_fs_mkdir_private(const char *path) {
    if (!path) {
        return -1;
    }
    return ensure_private_dir(path);
}

int vein_fs_read_private(const char *path, uint8_t *out_buf, size_t max_len) {
    if (!path || !out_buf || max_len == 0) {
        return -1;
    }
    int fd = open(path, O_RDONLY | O_NOFOLLOW | O_NONBLOCK);
    if (fd < 0) {
        if (errno == ENOENT) {
            return 0;
        }
        return -1;
    }
    struct stat st;
    if (fstat(fd, &st) != 0 || !S_ISREG(st.st_mode)) {
        close(fd);
        return -1;
    }
    size_t total = 0;
    while (total < max_len) {
        ssize_t n = read(fd, out_buf + total, max_len - total);
        if (n < 0) {
            if (errno == EINTR) {
                continue;
            }
            close(fd);
            return -1;
        }
        if (n == 0) {
            break;
        }
        total += (size_t)n;
    }
    uint8_t extra = 0;
    if (total == max_len) {
        ssize_t probe = read(fd, &extra, 1);
        if (probe > 0) {
            close(fd);
            return -2;
        }
    }
    close(fd);
    return (int)total;
}

int vein_fs_write_atomic_private(const char *dir_path, const char *file_path, const uint8_t *data, size_t data_len) {
    if (!dir_path || !file_path || !data) {
        return -1;
    }
    if (ensure_private_dir(dir_path) != 0) {
        return -1;
    }
    char tmp_path[4096];
    int written = snprintf(tmp_path, sizeof(tmp_path), "%s/.credentials.tmp.%ld", dir_path, (long)getpid());
    if (written <= 0 || (size_t)written >= sizeof(tmp_path)) {
        return -1;
    }
    int fd = open(tmp_path, O_WRONLY | O_CREAT | O_TRUNC | O_NOFOLLOW, 0600);
    if (fd < 0) {
        return -1;
    }
    size_t off = 0;
    while (off < data_len) {
        ssize_t n = write(fd, data + off, data_len - off);
        if (n < 0) {
            if (errno == EINTR) {
                continue;
            }
            close(fd);
            unlink(tmp_path);
            return -1;
        }
        off += (size_t)n;
    }
    if (fsync(fd) != 0 || fchmod(fd, 0600) != 0) {
        close(fd);
        unlink(tmp_path);
        return -1;
    }
    if (close(fd) != 0) {
        unlink(tmp_path);
        return -1;
    }
    if (rename(tmp_path, file_path) != 0) {
        unlink(tmp_path);
        return -1;
    }
    return 0;
}

int vein_unix_send(const char *sock_path, const uint8_t *payload, size_t payload_len) {
    if (!sock_path || !payload || payload_len == 0) {
        return -1;
    }
    struct sockaddr_un addr;
    memset(&addr, 0, sizeof(addr));
    size_t plen = strlen(sock_path);
    if (plen == 0 || plen >= sizeof(addr.sun_path)) {
        return -1;
    }
    addr.sun_family = AF_UNIX;
    memcpy(addr.sun_path, sock_path, plen + 1);

    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0) {
        return -1;
    }
    struct timeval tv;
    tv.tv_sec = 0;
    tv.tv_usec = 500000;
    setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv));
    setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv));

    if (connect(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
        close(fd);
        return -1;
    }
    size_t off = 0;
    while (off < payload_len) {
        ssize_t n = send(fd, payload + off, payload_len - off, 0);
        if (n < 0) {
            if (errno == EINTR) {
                continue;
            }
            close(fd);
            return -1;
        }
        off += (size_t)n;
    }
    uint8_t reply[256];
    ssize_t r = recv(fd, reply, sizeof(reply), 0);
    close(fd);
    return r >= 0 ? 0 : -1;
}

#endif
