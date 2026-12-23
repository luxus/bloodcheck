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

int bloodcheck_fs_mkdir_private(const char *path) {
    if (!path) {
        return -1;
    }
    return ensure_private_dir(path);
}

int bloodcheck_fs_read_private(const char *path, uint8_t *out_buf, size_t max_len) {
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

int bloodcheck_fs_write_atomic_private(const char *dir_path, const char *file_path, const uint8_t *data, size_t data_len) {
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

int bloodcheck_unix_send(const char *sock_path, const uint8_t *payload, size_t payload_len) {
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
