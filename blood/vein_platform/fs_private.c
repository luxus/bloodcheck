#define _POSIX_C_SOURCE 200809L
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <stdatomic.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

static atomic_ulong g_tmp_seq = 0;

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
    struct stat st;
    if (lstat(buf, &st) != 0 || !S_ISDIR(st.st_mode)) {
        return -1;
    }
    if (chmod(buf, 0700) != 0) {
        return -1;
    }
    return 0;
}

int vein_platform_fs_mkdir_private(const char *path) {
    if (!path) {
        return -1;
    }
    return ensure_private_dir(path);
}

int vein_platform_fs_read_private(const char *path, uint8_t *out_buf, size_t max_len) {
    if (!path || !out_buf || max_len == 0 || max_len > (size_t)INT_MAX) {
        return -1;
    }
    int fd = open(path, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC);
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
        ssize_t probe;
        do {
            probe = read(fd, &extra, 1);
        } while (probe < 0 && errno == EINTR);
        if (probe > 0) {
            close(fd);
            return -2;
        }
    }
    close(fd);
    return (int)total;
}

int vein_platform_fs_write_atomic_private(const char *dir_path, const char *file_path, const uint8_t *data, size_t data_len) {
    if (!dir_path || !file_path || !data) {
        return -1;
    }
    if (ensure_private_dir(dir_path) != 0) {
        return -1;
    }
    char tmp_path[4096];
    unsigned long seq = atomic_fetch_add(&g_tmp_seq, 1UL) + 1UL;
    int written = snprintf(tmp_path, sizeof(tmp_path), "%s/.settings.tmp.%ld.%lu", dir_path, (long)getpid(), seq);
    if (written <= 0 || (size_t)written >= sizeof(tmp_path)) {
        return -1;
    }
    int fd = open(tmp_path, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0600);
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
        if (n == 0) {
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

// kind: 0 missing, 1 regular file, 2 symlink, 3 other. Returns 0 on success.
int vein_platform_fs_stat(const char *path, uint64_t *out_len, uint64_t *out_dev, uint64_t *out_ino, int64_t *out_kind) {
    if (!path || !out_len || !out_dev || !out_ino || !out_kind) {
        return -1;
    }
    struct stat st;
    if (lstat(path, &st) != 0) {
        if (errno == ENOENT) {
            *out_len = 0;
            *out_dev = 0;
            *out_ino = 0;
            *out_kind = 0;
            return 0;
        }
        return -1;
    }
    *out_len = (uint64_t)st.st_size;
    *out_dev = (uint64_t)st.st_dev;
    *out_ino = (uint64_t)st.st_ino;
    if (S_ISLNK(st.st_mode)) {
        *out_kind = 2;
    } else if (S_ISREG(st.st_mode)) {
        *out_kind = 1;
    } else {
        *out_kind = 3;
    }
    return 0;
}

// Reads at most `cap` bytes at `offset`; returns bytes read, or a negative value on error.
int vein_platform_fs_read_at(const char *path, uint64_t offset, uint8_t *out_buf, size_t cap) {
    if (!path || !out_buf || cap == 0 || cap > (size_t)INT_MAX) {
        return -1;
    }
    int fd = open(path, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC);
    if (fd < 0) {
        return -1;
    }
    struct stat st;
    if (fstat(fd, &st) != 0 || !S_ISREG(st.st_mode)) {
        close(fd);
        return -1;
    }
    if (lseek(fd, (off_t)offset, SEEK_SET) < 0) {
        close(fd);
        return -1;
    }
    size_t total = 0;
    while (total < cap) {
        ssize_t n = read(fd, out_buf + total, cap - total);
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
    close(fd);
    return (int)total;
}

// Appends `data` to an existing regular file without following a final symlink.
int vein_platform_fs_append(const char *path, const uint8_t *data, size_t data_len) {
    if (!path || !data) {
        return -1;
    }
    int fd = open(path, O_WRONLY | O_APPEND | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC);
    if (fd < 0) {
        return -1;
    }
    struct stat st;
    if (fstat(fd, &st) != 0 || !S_ISREG(st.st_mode)) {
        close(fd);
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
            return -1;
        }
        if (n == 0) {
            close(fd);
            return -1;
        }
        off += (size_t)n;
    }
    close(fd);
    return 0;
}
