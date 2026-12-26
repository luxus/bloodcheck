#define _POSIX_C_SOURCE 200809L
#include <ctype.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <linux/input.h>
#include <linux/uinput.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <poll.h>
#include <signal.h>
#include <stdlib.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#ifndef MSG_NOSIGNAL
#define MSG_NOSIGNAL 0
#endif

static void set_fd_cloexec(int fd) {
    int flags = fcntl(fd, F_GETFD);
    if (flags >= 0) {
        (void)fcntl(fd, F_SETFD, flags | FD_CLOEXEC);
    }
}

static void set_fd_nonblock(int fd) {
    int flags = fcntl(fd, F_GETFL);
    if (flags >= 0) {
        (void)fcntl(fd, F_SETFL, flags | O_NONBLOCK);
    }
}

static void set_sock_timeout_ms(int fd, int timeout_ms) {
    if (timeout_ms <= 0) {
        timeout_ms = 500;
    }
    struct timeval tv;
    tv.tv_sec = timeout_ms / 1000;
    tv.tv_usec = (timeout_ms % 1000) * 1000;
    (void)setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv));
    (void)setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv));
}

static int fill_sockaddr_un(const char *sock_path, struct sockaddr_un *addr) {
    if (!sock_path || !addr) {
        return -1;
    }
    size_t plen = strlen(sock_path);
    if (plen == 0 || plen >= sizeof(addr->sun_path)) {
        return -1;
    }
    memset(addr, 0, sizeof(*addr));
    addr->sun_family = AF_UNIX;
    memcpy(addr->sun_path, sock_path, plen + 1);
    return 0;
}

static int write_all_sock(int fd, const uint8_t *buf, size_t len) {
    size_t off = 0;
    while (off < len) {
        ssize_t n = send(fd, buf + off, len - off, MSG_NOSIGNAL);
        if (n < 0) {
            if (errno == EINTR) {
                continue;
            }
            if (errno == EAGAIN || errno == EWOULDBLOCK) {
                return -2;
            }
            return -1;
        }
        if (n == 0) {
            return -1;
        }
        off += (size_t)n;
    }
    return 0;
}

static int is_ping_command(const uint8_t *buf, size_t len) {
    size_t start = 0;
    while (start < len && (buf[start] == ' ' || buf[start] == '\t')) {
        start++;
    }
    size_t end = len;
    while (end > start && (buf[end - 1] == ' ' || buf[end - 1] == '\t' || buf[end - 1] == '\r' || buf[end - 1] == '\n')) {
        end--;
    }
    return (end - start) == 4 && memcmp(buf + start, "ping", 4) == 0;
}

// Sends `req` over a Unix stream socket and reads the reply into `out_buf`.
// Returns bytes read (>= 0), -2 on timeout, or -1 on transport/argument error.
int vein_platform_unix_request(
    const char *sock_path,
    const uint8_t *req,
    size_t req_len,
    uint8_t *out_buf,
    size_t out_cap,
    int timeout_ms
) {
    if (!sock_path || (req_len > 0 && !req) || (out_cap > 0 && !out_buf) || out_cap > (size_t)INT_MAX) {
        return -1;
    }
    struct sockaddr_un addr;
    if (fill_sockaddr_un(sock_path, &addr) != 0) {
        return -1;
    }

    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0) {
        return -1;
    }
    set_fd_cloexec(fd);
    set_sock_timeout_ms(fd, timeout_ms);

    if (connect(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
        int err = errno;
        close(fd);
        return (err == EAGAIN || err == EWOULDBLOCK || err == ETIMEDOUT) ? -2 : -1;
    }

    if (req_len > 0) {
        int wrc = write_all_sock(fd, req, req_len);
        if (wrc != 0) {
            close(fd);
            return wrc;
        }
    }

    size_t total = 0;
    while (total < out_cap) {
        ssize_t n = recv(fd, out_buf + total, out_cap - total, 0);
        if (n < 0) {
            if (errno == EINTR) {
                continue;
            }
            if (errno == EAGAIN || errno == EWOULDBLOCK) {
                close(fd);
                return total > 0 ? (int)total : -2;
            }
            close(fd);
            return -1;
        }
        if (n == 0) {
            break;
        }
        total += (size_t)n;
    }

    close(fd);
    return (int)total;
}

// Binds a non-blocking Unix domain socket at `sock_path` with mode 0600.
// Probes any existing socket first and returns -2 if another server is live.
int vein_platform_unix_server_bind(const char *sock_path) {
    struct sockaddr_un addr;
    if (fill_sockaddr_un(sock_path, &addr) != 0) {
        return -1;
    }

    struct stat st;
    if (lstat(sock_path, &st) == 0) {
        if (!S_ISSOCK(st.st_mode)) {
            return -1;
        }
        int probe = socket(AF_UNIX, SOCK_STREAM, 0);
        if (probe < 0) {
            return -1;
        }
        set_fd_cloexec(probe);
        set_sock_timeout_ms(probe, 250);
        if (connect(probe, (struct sockaddr *)&addr, sizeof(addr)) == 0) {
            const uint8_t ping[] = "ping\n";
            (void)write_all_sock(probe, ping, sizeof(ping) - 1);
            close(probe);
            return -2;
        }
        int err = errno;
        close(probe);
        if (err == ECONNREFUSED || err == ENOENT) {
            (void)unlink(sock_path);
        } else {
            return -1;
        }
    }

    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0) {
        return -1;
    }
    set_fd_cloexec(fd);
    set_fd_nonblock(fd);

    if (bind(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
        close(fd);
        return -1;
    }
    if (chmod(sock_path, 0600) != 0) {
        close(fd);
        (void)unlink(sock_path);
        return -1;
    }
    if (listen(fd, 16) != 0) {
        close(fd);
        (void)unlink(sock_path);
        return -1;
    }
    return fd;
}

// Accepts at most 1 pending client, reads up to min(out_cap, 256) bytes, replies pong\n / ok\n, and closes it.
// Returns bytes read (> 0), 0 when no client or empty read, or -1 on error.
int vein_platform_unix_server_poll(int server_fd, uint8_t *out_buf, size_t out_cap) {
    if (server_fd < 0 || !out_buf || out_cap == 0) {
        return -1;
    }
    int client = accept(server_fd, NULL, NULL);
    if (client < 0) {
        if (errno == EAGAIN || errno == EWOULDBLOCK || errno == EINTR) {
            return 0;
        }
        return -1;
    }
    set_fd_cloexec(client);
    set_sock_timeout_ms(client, 500);

    size_t limit = out_cap < 256 ? out_cap : 256;
    size_t total = 0;
    while (total < limit) {
        ssize_t n = recv(client, out_buf + total, limit - total, 0);
        if (n < 0) {
            if (errno == EINTR) {
                continue;
            }
            break;
        }
        if (n == 0) {
            break;
        }
        size_t got = (size_t)n;
        int saw_nl = 0;
        for (size_t i = 0; i < got; i++) {
            if (out_buf[total + i] == '\n') {
                saw_nl = 1;
                break;
            }
        }
        total += got;
        if (saw_nl) {
            break;
        }
    }

    if (total > 0) {
        if (is_ping_command(out_buf, total)) {
            const uint8_t pong[] = "pong\n";
            (void)write_all_sock(client, pong, sizeof(pong) - 1);
        } else {
            const uint8_t ok[] = "ok\n";
            (void)write_all_sock(client, ok, sizeof(ok) - 1);
        }
    }
    close(client);
    return (int)total;
}

void vein_platform_unix_close(int fd, const char *unlink_path) {
    if (fd >= 0) {
        close(fd);
    }
    if (unlink_path && unlink_path[0] != '\0') {
        (void)unlink(unlink_path);
    }
}

// Returns 0 if /dev/uinput is writable, -1 on EACCES/EPERM, -2 on other open errors.
int vein_platform_uinput_writable(void) {
    int fd = open("/dev/uinput", O_WRONLY | O_NONBLOCK | O_CLOEXEC);
    if (fd >= 0) {
        close(fd);
        return 0;
    }
    if (errno == EACCES || errno == EPERM) {
        return -1;
    }
    return -2;
}

// Opens and registers the vein virtual keyboard device on /dev/uinput.
// Returns fd (>= 0), -1 on EACCES/EPERM, or -2 on other errors.
int vein_platform_uinput_open(void) {
    int fd = open("/dev/uinput", O_WRONLY | O_NONBLOCK | O_CLOEXEC);
    if (fd < 0) {
        return (errno == EACCES || errno == EPERM) ? -1 : -2;
    }

    if (ioctl(fd, UI_SET_EVBIT, EV_KEY) < 0) {
        close(fd);
        return -2;
    }

    static const int keycodes[] = {
        KEY_LEFTCTRL,
        KEY_RIGHTCTRL,
        KEY_LEFTSHIFT,
        KEY_RIGHTSHIFT,
        KEY_LEFTALT,
        KEY_RIGHTALT,
        KEY_LEFTMETA,
        KEY_RIGHTMETA,
        KEY_A,
        KEY_C,
        KEY_F,
        KEY_V,
        KEY_ENTER,
        KEY_LEFT,
        KEY_RIGHT,
    };
    for (size_t i = 0; i < sizeof(keycodes) / sizeof(keycodes[0]); i++) {
        if (ioctl(fd, UI_SET_KEYBIT, keycodes[i]) < 0) {
            close(fd);
            return -2;
        }
    }

    struct uinput_setup usetup;
    memset(&usetup, 0, sizeof(usetup));
    usetup.id.bustype = BUS_USB;
    usetup.id.vendor = 0x1234;
    usetup.id.product = 0x5678;
    usetup.id.version = 1;
    snprintf(usetup.name, UINPUT_MAX_NAME_SIZE, "vein virtual keyboard");

    if (ioctl(fd, UI_DEV_SETUP, &usetup) < 0) {
        close(fd);
        return -2;
    }
    if (ioctl(fd, UI_DEV_CREATE) < 0) {
        close(fd);
        return -2;
    }
    return fd;
}

static int write_all_fd(int fd, const uint8_t *buf, size_t len) {
    size_t off = 0;
    while (off < len) {
        ssize_t n = write(fd, buf + off, len - off);
        if (n < 0) {
            if (errno == EINTR) {
                continue;
            }
            return -1;
        }
        if (n == 0) {
            return -1;
        }
        off += (size_t)n;
    }
    return 0;
}

int vein_platform_uinput_emit(int fd, int keycode, int pressed) {
    if (fd < 0 || keycode < 0 || keycode > KEY_MAX) {
        return -1;
    }
    struct input_event events[2];
    memset(events, 0, sizeof(events));
    events[0].type = EV_KEY;
    events[0].code = (uint16_t)keycode;
    events[0].value = pressed ? 1 : 0;
    events[1].type = EV_SYN;
    events[1].code = SYN_REPORT;
    events[1].value = 0;
    return write_all_fd(fd, (const uint8_t *)events, sizeof(events));
}

void vein_platform_uinput_close(int fd) {
    if (fd >= 0) {
        (void)ioctl(fd, UI_DEV_DESTROY);
        close(fd);
    }
}

static int contains_icase(const char *haystack, const char *needle) {
    size_t nlen = strlen(needle);
    if (nlen == 0) {
        return 1;
    }
    for (const char *p = haystack; *p != '\0'; p++) {
        size_t i = 0;
        while (i < nlen && p[i] != '\0' && tolower((unsigned char)p[i]) == tolower((unsigned char)needle[i])) {
            i++;
        }
        if (i == nlen) {
            return 1;
        }
    }
    return 0;
}

static int test_bit(const uint8_t *bits, size_t bits_len, int bit) {
    size_t byte_idx = (size_t)bit / 8;
    if (byte_idx >= bits_len) {
        return 0;
    }
    return (bits[byte_idx] & (1u << (bit % 8))) != 0;
}

static int is_evdev_keyboard(int fd) {
    char name[256];
    memset(name, 0, sizeof(name));
    if (ioctl(fd, EVIOCGNAME(sizeof(name) - 1), name) >= 0) {
        if (contains_icase(name, "vein")) {
            return 0;
        }
    }
    uint8_t keybits[(KEY_MAX / 8) + 1];
    memset(keybits, 0, sizeof(keybits));
    if (ioctl(fd, EVIOCGBIT(EV_KEY, sizeof(keybits)), keybits) < 0) {
        return 0;
    }
    return test_bit(keybits, sizeof(keybits), KEY_A) && test_bit(keybits, sizeof(keybits), KEY_D);
}

int vein_platform_evdev_count_keyboards(void) {
    DIR *dir = opendir("/dev/input");
    if (!dir) {
        return 0;
    }
    int count = 0;
    struct dirent *ent;
    while ((ent = readdir(dir)) != NULL) {
        if (strncmp(ent->d_name, "event", 5) != 0) {
            continue;
        }
        char path[320];
        int written = snprintf(path, sizeof(path), "/dev/input/%s", ent->d_name);
        if (written <= 0 || (size_t)written >= sizeof(path)) {
            continue;
        }
        int fd = open(path, O_RDONLY | O_NONBLOCK | O_CLOEXEC);
        if (fd < 0) {
            continue;
        }
        if (is_evdev_keyboard(fd)) {
            count++;
        }
        close(fd);
    }
    closedir(dir);
    return count;
}

int vein_platform_evdev_open_all(int32_t *fds_out, size_t max_fds) {
    if (!fds_out || max_fds == 0) {
        return 0;
    }
    DIR *dir = opendir("/dev/input");
    if (!dir) {
        return 0;
    }
    size_t opened = 0;
    struct dirent *ent;
    while (opened < max_fds && (ent = readdir(dir)) != NULL) {
        if (strncmp(ent->d_name, "event", 5) != 0) {
            continue;
        }
        char path[320];
        int written = snprintf(path, sizeof(path), "/dev/input/%s", ent->d_name);
        if (written <= 0 || (size_t)written >= sizeof(path)) {
            continue;
        }
        int fd = open(path, O_RDONLY | O_NONBLOCK | O_CLOEXEC);
        if (fd < 0) {
            continue;
        }
        if (is_evdev_keyboard(fd)) {
            fds_out[opened++] = (int32_t)fd;
        } else {
            close(fd);
        }
    }
    closedir(dir);
    return (int)opened;
}

// Polls open keyboard fds for one non-repeat EV_KEY event.
// Returns 1 when an event was written to *out_code / *out_value,
// 0 when no event is ready, -1 on invalid args, or -(index + 2) if fds[index] disconnected.
int vein_platform_evdev_poll(
    const int32_t *fds,
    size_t count,
    int32_t *out_code,
    int32_t *out_value
) {
    if (!out_code || !out_value || (count > 0 && !fds)) {
        return -1;
    }
    for (size_t i = 0; i < count; i++) {
        int fd = fds[i];
        if (fd < 0) {
            continue;
        }
        for (;;) {
            struct input_event ev;
            ssize_t n = read(fd, &ev, sizeof(ev));
            if (n < 0) {
                if (errno == EINTR) {
                    continue;
                }
                if (errno == EAGAIN || errno == EWOULDBLOCK) {
                    break;
                }
                return -(int)(i + 2);
            }
            if ((size_t)n < sizeof(ev)) {
                break;
            }
            if (ev.type == EV_KEY && ev.value != 2) {
                *out_code = (int32_t)ev.code;
                *out_value = (int32_t)ev.value;
                return 1;
            }
        }
    }
    return 0;
}

void vein_platform_evdev_close_all(const int32_t *fds, size_t count) {
    if (!fds) {
        return;
    }
    for (size_t i = 0; i < count; i++) {
        if (fds[i] >= 0) {
            close(fds[i]);
        }
    }
}

static int is_evdev_mouse_wheel(int fd) {
    char name[256];
    memset(name, 0, sizeof(name));
    if (ioctl(fd, EVIOCGNAME(sizeof(name) - 1), name) >= 0) {
        if (contains_icase(name, "vein")) {
            return 0;
        }
    }
    uint8_t evbits[(EV_MAX / 8) + 1];
    memset(evbits, 0, sizeof(evbits));
    if (ioctl(fd, EVIOCGBIT(0, sizeof(evbits)), evbits) < 0) {
        return 0;
    }
    if (!test_bit(evbits, sizeof(evbits), EV_REL)) {
        return 0;
    }
    uint8_t relbits[(REL_MAX / 8) + 1];
    memset(relbits, 0, sizeof(relbits));
    if (ioctl(fd, EVIOCGBIT(EV_REL, sizeof(relbits)), relbits) < 0) {
        return 0;
    }
    return test_bit(relbits, sizeof(relbits), REL_WHEEL);
}

static int is_evdev_gamepad(int fd) {
    char name[256];
    memset(name, 0, sizeof(name));
    if (ioctl(fd, EVIOCGNAME(sizeof(name) - 1), name) >= 0) {
        if (contains_icase(name, "vein")) {
            return 0;
        }
    }
    uint8_t keybits[(KEY_MAX / 8) + 1];
    memset(keybits, 0, sizeof(keybits));
    if (ioctl(fd, EVIOCGBIT(EV_KEY, sizeof(keybits)), keybits) < 0) {
        return 0;
    }
    return test_bit(keybits, sizeof(keybits), BTN_GAMEPAD) || test_bit(keybits, sizeof(keybits), BTN_SOUTH);
}

static int open_evdev_matching(int32_t *fds_out, size_t max_fds, int (*predicate)(int)) {
    if (!fds_out || max_fds == 0) {
        return 0;
    }
    DIR *dir = opendir("/dev/input");
    if (!dir) {
        return 0;
    }
    size_t opened = 0;
    struct dirent *ent;
    while (opened < max_fds && (ent = readdir(dir)) != NULL) {
        if (strncmp(ent->d_name, "event", 5) != 0) {
            continue;
        }
        char path[320];
        int written = snprintf(path, sizeof(path), "/dev/input/%s", ent->d_name);
        if (written <= 0 || (size_t)written >= sizeof(path)) {
            continue;
        }
        int fd = open(path, O_RDONLY | O_NONBLOCK | O_CLOEXEC);
        if (fd < 0) {
            continue;
        }
        if (predicate(fd)) {
            fds_out[opened++] = (int32_t)fd;
        } else {
            close(fd);
        }
    }
    closedir(dir);
    return (int)opened;
}

int vein_platform_evdev_open_mice(int32_t *fds_out, size_t max_fds) {
    return open_evdev_matching(fds_out, max_fds, is_evdev_mouse_wheel);
}

// Polls open mouse fds for one EV_REL + REL_WHEEL event (ignoring REL_WHEEL_HI_RES).
// Returns 1 on event, 0 when none ready, -1 on invalid args, or -(index + 2) on disconnect.
int vein_platform_evdev_poll_wheel(const int32_t *fds, size_t count, int32_t *out_delta) {
    if (!out_delta || (count > 0 && !fds)) {
        return -1;
    }
    for (size_t i = 0; i < count; i++) {
        int fd = fds[i];
        if (fd < 0) {
            continue;
        }
        for (;;) {
            struct input_event ev;
            ssize_t n = read(fd, &ev, sizeof(ev));
            if (n < 0) {
                if (errno == EINTR) {
                    continue;
                }
                if (errno == EAGAIN || errno == EWOULDBLOCK) {
                    break;
                }
                return -(int)(i + 2);
            }
            if ((size_t)n < sizeof(ev)) {
                break;
            }
            if (ev.type == EV_REL && ev.code == REL_WHEEL && ev.value != 0) {
                *out_delta = (int32_t)ev.value;
                return 1;
            }
        }
    }
    return 0;
}

int vein_platform_evdev_open_gamepads(int32_t *fds_out, size_t max_fds) {
    return open_evdev_matching(fds_out, max_fds, is_evdev_gamepad);
}

int vein_platform_evdev_gamepad_abs_info(int32_t fd, int32_t axis_code, int32_t *out_min, int32_t *out_max) {
    if (fd < 0 || axis_code < 0 || axis_code > ABS_MAX || !out_min || !out_max) {
        return -1;
    }
    struct input_absinfo info;
    memset(&info, 0, sizeof(info));
    if (ioctl(fd, EVIOCGABS((unsigned int)axis_code), &info) < 0) {
        return -1;
    }
    *out_min = (int32_t)info.minimum;
    *out_max = (int32_t)info.maximum;
    return 0;
}

// Polls open gamepad fds for one EV_KEY (value != 2) or EV_ABS (sticks/triggers/hat0) event.
// Returns 1 on event, 0 when none ready, -1 on invalid args, or -(index + 2) on disconnect.
int vein_platform_evdev_gamepad_poll(
    const int32_t *fds,
    size_t count,
    int32_t *out_dev_idx,
    int32_t *out_type,
    int32_t *out_code,
    int32_t *out_value
) {
    if (!out_dev_idx || !out_type || !out_code || !out_value || (count > 0 && !fds)) {
        return -1;
    }
    for (size_t i = 0; i < count; i++) {
        int fd = fds[i];
        if (fd < 0) {
            continue;
        }
        for (;;) {
            struct input_event ev;
            ssize_t n = read(fd, &ev, sizeof(ev));
            if (n < 0) {
                if (errno == EINTR) {
                    continue;
                }
                if (errno == EAGAIN || errno == EWOULDBLOCK) {
                    break;
                }
                return -(int)(i + 2);
            }
            if ((size_t)n < sizeof(ev)) {
                break;
            }
            if (ev.type == EV_KEY && ev.value != 2) {
                *out_dev_idx = (int32_t)i;
                *out_type = (int32_t)EV_KEY;
                *out_code = (int32_t)ev.code;
                *out_value = (int32_t)ev.value;
                return 1;
            }
            if (ev.type == EV_ABS) {
                uint16_t c = ev.code;
                if (c == ABS_X || c == ABS_Y || c == ABS_RX || c == ABS_RY ||
                    c == ABS_Z || c == ABS_RZ || c == ABS_HAT0X || c == ABS_HAT0Y) {
                    *out_dev_idx = (int32_t)i;
                    *out_type = (int32_t)EV_ABS;
                    *out_code = (int32_t)c;
                    *out_value = (int32_t)ev.value;
                    return 1;
                }
            }
        }
    }
    return 0;
}

// --- WindowsNative stubs on Linux ---

int32_t vein_platform_win_cursor_pos(int32_t *out_x, int32_t *out_y) {
    (void)out_x; (void)out_y;
    return -1;
}
int32_t vein_platform_win_is_poe2_foreground(void) { return 0; }
int32_t vein_platform_win_send_vk(int32_t vk, int32_t extended, int32_t pressed) {
    (void)vk; (void)extended; (void)pressed;
    return -1;
}
int32_t vein_platform_win_key_down(int32_t vk) { (void)vk; return 0; }
int32_t vein_platform_win_open_url(const char *url) { (void)url; return -1; }
int32_t vein_platform_win_exe_path(uint8_t *out_buf, size_t out_cap) {
    (void)out_buf; (void)out_cap;
    return -1;
}
int32_t vein_platform_win_register_chrome_host(const char *host_name, const char *manifest_path) {
    (void)host_name; (void)manifest_path;
    return -1;
}
int32_t vein_platform_win_pipe_send(const char *pipe_name, const uint8_t *req, size_t req_len, uint8_t *out_buf, size_t out_cap) {
    (void)pipe_name; (void)req; (void)req_len; (void)out_buf; (void)out_cap;
    return -1;
}
int64_t vein_platform_win_pipe_server_open(const char *pipe_name) { (void)pipe_name; return 0; }
int32_t vein_platform_win_pipe_server_poll(int64_t handle, uint8_t *out_buf, size_t out_cap) {
    (void)handle; (void)out_buf; (void)out_cap;
    return -1;
}
void vein_platform_win_pipe_server_close(int64_t handle) { (void)handle; }
int64_t vein_platform_win_tray_start(const char *league, const char *tooltip) {
    (void)league; (void)tooltip;
    return 0;
}
int32_t vein_platform_win_tray_poll(int64_t handle) { (void)handle; return 0; }
void vein_platform_win_tray_update(int64_t handle, const char *league, const char *tooltip) {
    (void)handle; (void)league; (void)tooltip;
}
void vein_platform_win_tray_close(int64_t handle) { (void)handle; }
int32_t vein_platform_win_notify(int64_t handle, const char *title, const char *body) {
    (void)handle; (void)title; (void)body;
    return 0;
}
int32_t vein_platform_win_focus_own_window(void) { return 0; }
int64_t vein_platform_win_hotkey_start(void) { return 0; }
void vein_platform_win_hotkey_clear(int64_t handle) { (void)handle; }
int32_t vein_platform_win_hotkey_add(int64_t handle, int32_t id, int32_t vk, int32_t mods_mask, int32_t scope) {
    (void)handle; (void)id; (void)vk; (void)mods_mask; (void)scope;
    return 0;
}
void vein_platform_win_hotkey_set_paused(int64_t handle, int32_t paused) {
    (void)handle; (void)paused;
}
void vein_platform_win_hotkey_set_stash_scroll(int64_t handle, int32_t enabled, int32_t reverse) {
    (void)handle; (void)enabled; (void)reverse;
}
int32_t vein_platform_win_hotkey_poll(int64_t handle, int32_t *out_id, int32_t *out_mods_mask) {
    (void)handle; (void)out_id; (void)out_mods_mask;
    return 0;
}
void vein_platform_win_hotkey_stop(int64_t handle) { (void)handle; }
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
    (void)now_ms; (void)out_slot; (void)out_buttons;
    (void)out_lt; (void)out_rt; (void)out_lx; (void)out_ly; (void)out_rx; (void)out_ry;
    return 0;
}
int32_t vein_platform_win_poe2_exe_dir(uint8_t *out_buf, size_t out_cap) {
    (void)out_buf; (void)out_cap;
    return -1;
}

// --- Hidden-window Wayland / X11 clipboard helpers (wl-copy / wl-paste / xclip) ---

static int write_all_clip(int fd, const uint8_t *buf, size_t len) {
    size_t off = 0;
    while (off < len) {
        ssize_t n = write(fd, buf + off, len - off);
        if (n < 0) {
            if (errno == EINTR) continue;
            return -1;
        }
        if (n == 0) return -1;
        off += (size_t)n;
    }
    return 0;
}

int32_t vein_platform_linux_clip_write(const uint8_t *data, size_t len, const char *x11_display) {
    if (!data && len > 0) return -1;
    int in_pipe[2];
    if (pipe(in_pipe) != 0) return -1;
    set_fd_cloexec(in_pipe[0]);
    set_fd_cloexec(in_pipe[1]);

    pid_t pid = fork();
    if (pid < 0) {
        close(in_pipe[0]);
        close(in_pipe[1]);
        return -1;
    }
    if (pid == 0) {
        close(in_pipe[1]);
        (void)dup2(in_pipe[0], STDIN_FILENO);
        close(in_pipe[0]);
        int devnull = open("/dev/null", O_WRONLY);
        if (devnull >= 0) {
            (void)dup2(devnull, STDOUT_FILENO);
            (void)dup2(devnull, STDERR_FILENO);
            if (devnull > STDERR_FILENO) close(devnull);
        }
        if (x11_display && x11_display[0] != '\0') {
            (void)setenv("DISPLAY", x11_display, 1);
            char *const argv[] = { (char *)"xclip", (char *)"-selection", (char *)"clipboard", (char *)"-in", NULL };
            execvp("xclip", argv);
        } else {
            char *const argv[] = { (char *)"wl-copy", NULL };
            execvp("wl-copy", argv);
        }
        _exit(127);
    }

    close(in_pipe[0]);
    int wr_rc = (len == 0) ? 0 : write_all_clip(in_pipe[1], data, len);
    close(in_pipe[1]);

    int status = 0;
    while (waitpid(pid, &status, 0) < 0) {
        if (errno != EINTR) return -1;
    }
    if (wr_rc != 0 || !WIFEXITED(status) || WEXITSTATUS(status) != 0) {
        return -1;
    }
    return 0;
}

int32_t vein_platform_linux_clip_read(uint8_t *out_buf, size_t out_cap, const char *x11_display) {
    if (!out_buf || out_cap == 0 || out_cap > (size_t)INT_MAX) return -1;
    int out_pipe[2];
    if (pipe(out_pipe) != 0) return -1;
    set_fd_cloexec(out_pipe[0]);
    set_fd_cloexec(out_pipe[1]);
    set_fd_nonblock(out_pipe[0]);

    pid_t pid = fork();
    if (pid < 0) {
        close(out_pipe[0]);
        close(out_pipe[1]);
        return -1;
    }
    if (pid == 0) {
        close(out_pipe[0]);
        int devnull = open("/dev/null", O_RDWR);
        if (devnull >= 0) {
            (void)dup2(devnull, STDIN_FILENO);
            (void)dup2(devnull, STDERR_FILENO);
            if (devnull > STDERR_FILENO) close(devnull);
        }
        (void)dup2(out_pipe[1], STDOUT_FILENO);
        close(out_pipe[1]);
        if (x11_display && x11_display[0] != '\0') {
            (void)setenv("DISPLAY", x11_display, 1);
            char *const argv[] = { (char *)"xclip", (char *)"-selection", (char *)"clipboard", (char *)"-out", NULL };
            execvp("xclip", argv);
        } else {
            char *const argv[] = { (char *)"wl-paste", (char *)"--no-newline", NULL };
            execvp("wl-paste", argv);
        }
        _exit(127);
    }

    close(out_pipe[1]);
    size_t total = 0;
    struct timespec start, now;
    (void)clock_gettime(CLOCK_MONOTONIC, &start);
    int timed_out = 0;

    for (;;) {
        if (total >= out_cap) break;
        (void)clock_gettime(CLOCK_MONOTONIC, &now);
        long elapsed_ms = (now.tv_sec - start.tv_sec) * 1000L + (now.tv_nsec - start.tv_nsec) / 1000000L;
        if (elapsed_ms >= 400L) {
            timed_out = 1;
            break;
        }
        int rem_ms = (int)(400L - elapsed_ms);
        struct pollfd pfd;
        pfd.fd = out_pipe[0];
        pfd.events = POLLIN;
        int pr = poll(&pfd, 1, rem_ms);
        if (pr < 0) {
            if (errno == EINTR) continue;
            break;
        }
        if (pr == 0) {
            timed_out = 1;
            break;
        }
        ssize_t n = read(out_pipe[0], out_buf + total, out_cap - total);
        if (n > 0) {
            total += (size_t)n;
        } else if (n == 0) {
            break;
        } else if (errno == EAGAIN || errno == EWOULDBLOCK || errno == EINTR) {
            continue;
        } else {
            break;
        }
    }
    close(out_pipe[0]);
    if (timed_out) {
        (void)kill(pid, SIGKILL);
    }
    int status = 0;
    while (waitpid(pid, &status, 0) < 0) {
        if (errno != EINTR) break;
    }
    if (timed_out) return -1;
    // Empty/non-text clipboard causes wl-paste to exit non-zero with 0 bytes.
    if (!WIFEXITED(status) || WEXITSTATUS(status) != 0) {
        return 0;
    }
    return (int32_t)total;
}

int32_t vein_platform_win_clip_write(const uint8_t *data, size_t len) {
    (void)data; (void)len; return -1;
}
int32_t vein_platform_win_clip_read(uint8_t *out_buf, size_t out_cap) {
    (void)out_buf; (void)out_cap; return -1;
}

int32_t vein_platform_linux_prefers_reduced_motion(void) {
    const char *prm = getenv("PREFERS_REDUCED_MOTION");
    if (prm && (strcmp(prm, "1") == 0 || strcmp(prm, "true") == 0)) {
        return 1;
    }
    const char *gtk = getenv("GTK_ENABLE_ANIMATIONS");
    if (gtk && (strcmp(gtk, "0") == 0 || strcmp(gtk, "false") == 0)) {
        return 1;
    }
    return 0;
}

int32_t vein_platform_linux_apply_update_and_restart(const char *staged_path, const char *target_path) {
    if (!staged_path || !target_path || staged_path[0] == '\0' || target_path[0] == '\0') {
        return -1;
    }
    // Defense-in-depth: never overwrite package-manager-owned locations.
    if (strncmp(target_path, "/nix/store/", 11) == 0 || strncmp(target_path, "/usr/", 5) == 0) {
        return -1;
    }
    char tmp_path[4096];
    int n = snprintf(tmp_path, sizeof(tmp_path), "%s.update.%ld", target_path, (long)getpid());
    if (n <= 0 || (size_t)n >= sizeof(tmp_path)) {
        return -1;
    }
    int src_fd = open(staged_path, O_RDONLY | O_CLOEXEC | O_NOFOLLOW);
    if (src_fd < 0) {
        return -1;
    }
    struct stat src_st;
    if (fstat(src_fd, &src_st) != 0 || !S_ISREG(src_st.st_mode)) {
        close(src_fd);
        return -1;
    }
    int dst_fd = open(tmp_path, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0755);
    if (dst_fd < 0) {
        close(src_fd);
        return -1;
    }
    uint8_t buf[16384];
    ssize_t rd = 0;
    int copy_ok = 1;
    while ((rd = read(src_fd, buf, sizeof(buf))) != 0) {
        if (rd < 0) {
            if (errno == EINTR) continue;
            copy_ok = 0;
            break;
        }
        ssize_t off = 0;
        while (off < rd) {
            ssize_t wr = write(dst_fd, buf + off, (size_t)(rd - off));
            if (wr < 0) {
                if (errno == EINTR) continue;
                copy_ok = 0;
                break;
            }
            if (wr == 0) {
                copy_ok = 0;
                break;
            }
            off += wr;
        }
        if (!copy_ok) break;
    }
    close(src_fd);
    if (copy_ok && fsync(dst_fd) != 0) {
        copy_ok = 0;
    }
    if (close(dst_fd) != 0) {
        copy_ok = 0;
    }
    if (!copy_ok) {
        (void)unlink(tmp_path);
        return -1;
    }
    if (rename(tmp_path, target_path) != 0) {
        (void)unlink(tmp_path);
        return -1;
    }
    (void)unlink(staged_path);
    pid_t pid = fork();
    if (pid < 0) {
        return -1;
    }
    if (pid == 0) {
        (void)setsid();
        execl(target_path, target_path, (char *)NULL);
        _exit(127);
    }
    return 0;
}

int32_t vein_platform_linux_open_url(const char *url) {
    if (!url || url[0] == '\0') {
        return -1;
    }
    pid_t pid = fork();
    if (pid < 0) {
        return -1;
    }
    if (pid == 0) {
        (void)setsid();
        pid_t grand = fork();
        if (grand < 0) {
            _exit(127);
        }
        if (grand > 0) {
            _exit(0);
        }
        int devnull = open("/dev/null", O_RDWR | O_CLOEXEC);
        if (devnull >= 0) {
            (void)dup2(devnull, STDIN_FILENO);
            (void)dup2(devnull, STDOUT_FILENO);
            (void)dup2(devnull, STDERR_FILENO);
            if (devnull > STDERR_FILENO) {
                close(devnull);
            }
        }
        execlp("xdg-open", "xdg-open", url, (char *)NULL);
        _exit(127);
    }
    int status = 0;
    while (waitpid(pid, &status, 0) < 0 && errno == EINTR) {
    }
    return (WIFEXITED(status) && WEXITSTATUS(status) == 0) ? 0 : -1;
}

int32_t vein_platform_win_prefers_reduced_motion(void) { return 0; }
int32_t vein_platform_win_apply_update_and_restart(const char *staged_path, const char *target_exe, int32_t is_installer) {
    (void)staged_path; (void)target_exe; (void)is_installer; return -1;
}
int32_t vein_platform_win_cleanup_old_exe(const char *target_exe) {
    (void)target_exe; return 0;
}
