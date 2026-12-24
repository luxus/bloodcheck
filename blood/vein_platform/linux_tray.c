// Native Linux system tray via org.kde.StatusNotifierItem + com.canonical.dbusmenu
// using dlopen("libsystemd.so.0") sd-bus (zero compile-time dbus/systemd headers).
#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif

#if defined(__linux__)

#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <math.h>
#include <poll.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

typedef struct sd_bus sd_bus;
typedef struct sd_bus_slot sd_bus_slot;
typedef struct sd_bus_message sd_bus_message;
typedef struct sd_bus_error {
    const char *name;
    const char *message;
    int _need_free;
} sd_bus_error;
typedef int (*sd_bus_message_handler_t)(sd_bus_message *m, void *userdata, sd_bus_error *ret_error);

typedef struct SdBusApi {
    void *lib;
    int (*open_user)(sd_bus **ret);
    sd_bus *(*unref)(sd_bus *bus);
    int (*request_name)(sd_bus *bus, const char *name, uint64_t flags);
    int (*add_object)(sd_bus *bus, sd_bus_slot **slot, const char *path, sd_bus_message_handler_t cb, void *userdata);
    sd_bus_slot *(*slot_unref)(sd_bus_slot *slot);
    int (*call_method)(sd_bus *bus, const char *dest, const char *path, const char *iface, const char *member,
                       sd_bus_error *ret_error, sd_bus_message **reply, const char *types, ...);
    int (*send)(sd_bus *bus, sd_bus_message *m, uint64_t *cookie);
    int (*flush)(sd_bus *bus);
    int (*process)(sd_bus *bus, sd_bus_message **r);
    int (*get_fd)(sd_bus *bus);
    int (*emit_signal)(sd_bus *bus, const char *path, const char *iface, const char *member, const char *types, ...);
    int (*reply_method_return)(sd_bus_message *call, const char *types, ...);
    int (*reply_method_errorf)(sd_bus_message *call, const char *name, const char *format, ...);
    int (*msg_new_method_return)(sd_bus_message *call, sd_bus_message **m);
    sd_bus_message *(*msg_unref)(sd_bus_message *m);
    int (*msg_is_method_call)(sd_bus_message *m, const char *iface, const char *member);
    int (*msg_read_basic)(sd_bus_message *m, char type, void *p);
    int (*msg_append_basic)(sd_bus_message *m, char type, const void *p);
    int (*msg_open_container)(sd_bus_message *m, char type, const char *contents);
    int (*msg_close_container)(sd_bus_message *m);
    int (*msg_append_array)(sd_bus_message *m, char type, const void *ptr, size_t size);
    int (*msg_enter_container)(sd_bus_message *m, char type, const char *contents);
    int (*msg_exit_container)(sd_bus_message *m);
    int (*msg_skip)(sd_bus_message *m, const char *types);
} SdBusApi;

static int load_sdbus(SdBusApi *api) {
    memset(api, 0, sizeof(*api));
    api->lib = dlopen("libsystemd.so.0", RTLD_LAZY | RTLD_LOCAL);
    if (!api->lib) {
        api->lib = dlopen("/run/current-system/sw/lib/libsystemd.so.0", RTLD_LAZY | RTLD_LOCAL);
    }
    if (!api->lib) {
        return -1;
    }
#define LOAD_SYM(field, sym) \
    do { \
        void *_p = dlsym(api->lib, sym); \
        if (!_p) { dlclose(api->lib); api->lib = NULL; return -1; } \
        memcpy(&(api->field), &_p, sizeof(_p)); \
    } while (0)

    LOAD_SYM(open_user, "sd_bus_open_user");
    LOAD_SYM(unref, "sd_bus_unref");
    LOAD_SYM(request_name, "sd_bus_request_name");
    LOAD_SYM(add_object, "sd_bus_add_object");
    LOAD_SYM(slot_unref, "sd_bus_slot_unref");
    LOAD_SYM(call_method, "sd_bus_call_method");
    LOAD_SYM(send, "sd_bus_send");
    LOAD_SYM(flush, "sd_bus_flush");
    LOAD_SYM(process, "sd_bus_process");
    LOAD_SYM(get_fd, "sd_bus_get_fd");
    LOAD_SYM(emit_signal, "sd_bus_emit_signal");
    LOAD_SYM(reply_method_return, "sd_bus_reply_method_return");
    LOAD_SYM(reply_method_errorf, "sd_bus_reply_method_errorf");
    LOAD_SYM(msg_new_method_return, "sd_bus_message_new_method_return");
    LOAD_SYM(msg_unref, "sd_bus_message_unref");
    LOAD_SYM(msg_is_method_call, "sd_bus_message_is_method_call");
    LOAD_SYM(msg_read_basic, "sd_bus_message_read_basic");
    LOAD_SYM(msg_append_basic, "sd_bus_message_append_basic");
    LOAD_SYM(msg_open_container, "sd_bus_message_open_container");
    LOAD_SYM(msg_close_container, "sd_bus_message_close_container");
    LOAD_SYM(msg_append_array, "sd_bus_message_append_array");
    LOAD_SYM(msg_enter_container, "sd_bus_message_enter_container");
    LOAD_SYM(msg_exit_container, "sd_bus_message_exit_container");
    LOAD_SYM(msg_skip, "sd_bus_message_skip");
#undef LOAD_SYM
    return 0;
}

static double dist_to_seg(double px, double py, double ax, double ay, double bx, double by) {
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

static uint8_t clamp_u8(double v) {
    if (v <= 0.0) return 0;
    if (v >= 255.0) return 255;
    return (uint8_t)(v + 0.5);
}

static void render_vein_argb32(uint8_t *out, uint32_t size) {
    double s = (double)size;
    double half = s * 0.5;
    double rad = s * 0.22;
    double inner_h = half - s * 0.05;
    double ax = s * 0.24, ay = s * 0.25;
    double mx = s * 0.50, my = s * 0.77;
    double bx = s * 0.76, by = s * 0.25;
    for (uint32_t y = 0; y < size; y++) {
        for (uint32_t x = 0; x < size; x++) {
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
            double d1 = dist_to_seg(px, py, ax, ay, mx, my);
            double d2 = dist_to_seg(px, py, bx, by, mx, my);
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

            size_t idx = ((size_t)y * (size_t)size + (size_t)x) * 4u;
            out[idx + 0] = clamp_u8(alpha * 255.0);
            out[idx + 1] = clamp_u8(r);
            out[idx + 2] = clamp_u8(g);
            out[idx + 3] = clamp_u8(b);
        }
    }
}

enum {
    TRAY_ACT_ACTIVATE = 1,
    TRAY_ACT_PRICE_CHECK = 2,
    TRAY_ACT_ITEM_SEARCH = 3,
    TRAY_ACT_TOGGLE = 4,
    TRAY_ACT_SETTINGS = 5,
    TRAY_ACT_QUIT = 6,
};

static const char *SNI_XML =
    "<!DOCTYPE node PUBLIC \"-//freedesktop//DTD D-BUS Object Introspection 1.0//EN\"\n"
    " \"http://www.freedesktop.org/standards/dbus/1.0/introspect.dtd\">\n"
    "<node>\n"
    "  <interface name=\"org.kde.StatusNotifierItem\">\n"
    "    <property name=\"Category\" type=\"s\" access=\"read\"/>\n"
    "    <property name=\"Id\" type=\"s\" access=\"read\"/>\n"
    "    <property name=\"Title\" type=\"s\" access=\"read\"/>\n"
    "    <property name=\"Status\" type=\"s\" access=\"read\"/>\n"
    "    <property name=\"WindowId\" type=\"u\" access=\"read\"/>\n"
    "    <property name=\"ItemIsMenu\" type=\"b\" access=\"read\"/>\n"
    "    <property name=\"Menu\" type=\"o\" access=\"read\"/>\n"
    "    <property name=\"IconName\" type=\"s\" access=\"read\"/>\n"
    "    <property name=\"IconThemePath\" type=\"s\" access=\"read\"/>\n"
    "    <property name=\"OverlayIconName\" type=\"s\" access=\"read\"/>\n"
    "    <property name=\"AttentionIconName\" type=\"s\" access=\"read\"/>\n"
    "    <property name=\"IconPixmap\" type=\"a(iiay)\" access=\"read\"/>\n"
    "    <property name=\"ToolTip\" type=\"(sa(iiay)ss)\" access=\"read\"/>\n"
    "    <method name=\"Activate\"><arg name=\"x\" type=\"i\" direction=\"in\"/><arg name=\"y\" type=\"i\" direction=\"in\"/></method>\n"
    "    <method name=\"SecondaryActivate\"><arg name=\"x\" type=\"i\" direction=\"in\"/><arg name=\"y\" type=\"i\" direction=\"in\"/></method>\n"
    "    <method name=\"ContextMenu\"><arg name=\"x\" type=\"i\" direction=\"in\"/><arg name=\"y\" type=\"i\" direction=\"in\"/></method>\n"
    "    <method name=\"Scroll\"><arg name=\"delta\" type=\"i\" direction=\"in\"/><arg name=\"orientation\" type=\"s\" direction=\"in\"/></method>\n"
    "    <signal name=\"NewTitle\"/>\n"
    "    <signal name=\"NewIcon\"/>\n"
    "    <signal name=\"NewToolTip\"/>\n"
    "    <signal name=\"NewStatus\"><arg name=\"status\" type=\"s\"/></signal>\n"
    "  </interface>\n"
    "</node>\n";

static const char *MENU_XML =
    "<!DOCTYPE node PUBLIC \"-//freedesktop//DTD D-BUS Object Introspection 1.0//EN\"\n"
    " \"http://www.freedesktop.org/standards/dbus/1.0/introspect.dtd\">\n"
    "<node>\n"
    "  <interface name=\"com.canonical.dbusmenu\">\n"
    "    <property name=\"Version\" type=\"u\" access=\"read\"/>\n"
    "    <property name=\"TextDirection\" type=\"s\" access=\"read\"/>\n"
    "    <property name=\"Status\" type=\"s\" access=\"read\"/>\n"
    "    <property name=\"IconThemePath\" type=\"as\" access=\"read\"/>\n"
    "    <method name=\"GetLayout\">\n"
    "      <arg name=\"parentId\" type=\"i\" direction=\"in\"/>\n"
    "      <arg name=\"recursionDepth\" type=\"i\" direction=\"in\"/>\n"
    "      <arg name=\"propertyNames\" type=\"as\" direction=\"in\"/>\n"
    "      <arg name=\"revision\" type=\"u\" direction=\"out\"/>\n"
    "      <arg name=\"layout\" type=\"(ia{sv}av)\" direction=\"out\"/>\n"
    "    </method>\n"
    "    <method name=\"GetGroupProperties\">\n"
    "      <arg name=\"ids\" type=\"ai\" direction=\"in\"/>\n"
    "      <arg name=\"propertyNames\" type=\"as\" direction=\"in\"/>\n"
    "      <arg name=\"properties\" type=\"a(ia{sv})\" direction=\"out\"/>\n"
    "    </method>\n"
    "    <method name=\"AboutToShow\">\n"
    "      <arg name=\"id\" type=\"i\" direction=\"in\"/>\n"
    "      <arg name=\"needUpdate\" type=\"b\" direction=\"out\"/>\n"
    "    </method>\n"
    "    <method name=\"Event\">\n"
    "      <arg name=\"id\" type=\"i\" direction=\"in\"/>\n"
    "      <arg name=\"eventId\" type=\"s\" direction=\"in\"/>\n"
    "      <arg name=\"data\" type=\"v\" direction=\"in\"/>\n"
    "      <arg name=\"timestamp\" type=\"u\" direction=\"in\"/>\n"
    "    </method>\n"
    "    <method name=\"EventGroup\">\n"
    "      <arg name=\"events\" type=\"a(isvu)\" direction=\"in\"/>\n"
    "      <arg name=\"idErrors\" type=\"ai\" direction=\"out\"/>\n"
    "    </method>\n"
    "    <signal name=\"LayoutUpdated\">\n"
    "      <arg name=\"revision\" type=\"u\"/>\n"
    "      <arg name=\"parent\" type=\"i\"/>\n"
    "    </signal>\n"
    "  </interface>\n"
    "</node>\n";

typedef struct LinuxTray {
    SdBusApi api;
    sd_bus *bus;
    sd_bus_slot *sni_slot;
    sd_bus_slot *menu_slot;
    int ctrl_pipe[2];
    int action_pipe[2];
    pthread_t thread;
    pthread_mutex_t mu;
    atomic_int stop;
    int dirty;
    uint32_t revision;
    char bus_name[128];
    char league[160];
    char tooltip[256];
    uint8_t icon32[32 * 32 * 4];
    uint8_t icon64[64 * 64 * 4];
} LinuxTray;

static atomic_uint g_tray_counter = 0;

static void copy_str_safe(char *dst, size_t cap, const char *src) {
    if (cap == 0) return;
    if (!src) { dst[0] = '\0'; return; }
    snprintf(dst, cap, "%s", src);
}

static void push_action(LinuxTray *t, uint8_t code) {
    ssize_t n;
    do {
        n = write(t->action_pipe[1], &code, 1);
    } while (n < 0 && errno == EINTR);
}

static int make_nb_pipe(int fds[2]) {
    if (pipe(fds) != 0) return -1;
    for (int i = 0; i < 2; i++) {
        int fl = fcntl(fds[i], F_GETFL, 0);
        if (fl >= 0) fcntl(fds[i], F_SETFL, fl | O_NONBLOCK);
        fcntl(fds[i], F_SETFD, FD_CLOEXEC);
    }
    return 0;
}

static int append_dict_str(SdBusApi *api, sd_bus_message *m, const char *k, const char *v) {
    int r = api->msg_open_container(m, 'e', "sv");
    if (r < 0) return r;
    r = api->msg_append_basic(m, 's', k);
    if (r < 0) return r;
    r = api->msg_open_container(m, 'v', "s");
    if (r < 0) return r;
    r = api->msg_append_basic(m, 's', v ? v : "");
    if (r < 0) return r;
    r = api->msg_close_container(m);
    if (r < 0) return r;
    return api->msg_close_container(m);
}

static int append_dict_obj(SdBusApi *api, sd_bus_message *m, const char *k, const char *v) {
    int r = api->msg_open_container(m, 'e', "sv");
    if (r < 0) return r;
    r = api->msg_append_basic(m, 's', k);
    if (r < 0) return r;
    r = api->msg_open_container(m, 'v', "o");
    if (r < 0) return r;
    r = api->msg_append_basic(m, 'o', v);
    if (r < 0) return r;
    r = api->msg_close_container(m);
    if (r < 0) return r;
    return api->msg_close_container(m);
}

static int append_dict_u32(SdBusApi *api, sd_bus_message *m, const char *k, uint32_t v) {
    int r = api->msg_open_container(m, 'e', "sv");
    if (r < 0) return r;
    r = api->msg_append_basic(m, 's', k);
    if (r < 0) return r;
    r = api->msg_open_container(m, 'v', "u");
    if (r < 0) return r;
    r = api->msg_append_basic(m, 'u', &v);
    if (r < 0) return r;
    r = api->msg_close_container(m);
    if (r < 0) return r;
    return api->msg_close_container(m);
}

static int append_dict_bool(SdBusApi *api, sd_bus_message *m, const char *k, int v) {
    int r = api->msg_open_container(m, 'e', "sv");
    if (r < 0) return r;
    r = api->msg_append_basic(m, 's', k);
    if (r < 0) return r;
    r = api->msg_open_container(m, 'v', "b");
    if (r < 0) return r;
    r = api->msg_append_basic(m, 'b', &v);
    if (r < 0) return r;
    r = api->msg_close_container(m);
    if (r < 0) return r;
    return api->msg_close_container(m);
}

static int append_dict_empty_as(SdBusApi *api, sd_bus_message *m, const char *k) {
    int r = api->msg_open_container(m, 'e', "sv");
    if (r < 0) return r;
    r = api->msg_append_basic(m, 's', k);
    if (r < 0) return r;
    r = api->msg_open_container(m, 'v', "as");
    if (r < 0) return r;
    r = api->msg_open_container(m, 'a', "s");
    if (r < 0) return r;
    r = api->msg_close_container(m);
    if (r < 0) return r;
    r = api->msg_close_container(m);
    if (r < 0) return r;
    return api->msg_close_container(m);
}

static int append_icon_pixmap_value(LinuxTray *t, sd_bus_message *m) {
    SdBusApi *api = &t->api;
    int r = api->msg_open_container(m, 'a', "(iiay)");
    if (r < 0) return r;

    int32_t sizes[2] = { 32, 64 };
    const uint8_t *bufs[2] = { t->icon32, t->icon64 };
    size_t lens[2] = { sizeof(t->icon32), sizeof(t->icon64) };
    for (int i = 0; i < 2; i++) {
        r = api->msg_open_container(m, 'r', "iiay");
        if (r < 0) return r;
        r = api->msg_append_basic(m, 'i', &sizes[i]);
        if (r < 0) return r;
        r = api->msg_append_basic(m, 'i', &sizes[i]);
        if (r < 0) return r;
        r = api->msg_append_array(m, 'y', bufs[i], lens[i]);
        if (r < 0) return r;
        r = api->msg_close_container(m);
        if (r < 0) return r;
    }
    return api->msg_close_container(m);
}

static int append_tooltip_value(LinuxTray *t, sd_bus_message *m) {
    SdBusApi *api = &t->api;
    char tip[256];
    pthread_mutex_lock(&t->mu);
    copy_str_safe(tip, sizeof(tip), t->tooltip);
    pthread_mutex_unlock(&t->mu);

    int r = api->msg_open_container(m, 'r', "sa(iiay)ss");
    if (r < 0) return r;
    r = api->msg_append_basic(m, 's', "");
    if (r < 0) return r;
    r = api->msg_open_container(m, 'a', "(iiay)");
    if (r < 0) return r;
    r = api->msg_close_container(m);
    if (r < 0) return r;
    r = api->msg_append_basic(m, 's', "vein");
    if (r < 0) return r;
    r = api->msg_append_basic(m, 's', tip);
    if (r < 0) return r;
    return api->msg_close_container(m);
}

static int append_sni_prop(LinuxTray *t, sd_bus_message *m, const char *prop, int in_dict) {
    SdBusApi *api = &t->api;
    if (in_dict) {
        int r = api->msg_open_container(m, 'e', "sv");
        if (r < 0) return r;
        r = api->msg_append_basic(m, 's', prop);
        if (r < 0) return r;
    }
    int r = 0;
    if (strcmp(prop, "Category") == 0) {
        r = api->msg_open_container(m, 'v', "s");
        if (r >= 0) r = api->msg_append_basic(m, 's', "ApplicationStatus");
        if (r >= 0) r = api->msg_close_container(m);
    } else if (strcmp(prop, "Id") == 0) {
        r = api->msg_open_container(m, 'v', "s");
        if (r >= 0) r = api->msg_append_basic(m, 's', "dev.vein");
        if (r >= 0) r = api->msg_close_container(m);
    } else if (strcmp(prop, "Title") == 0) {
        r = api->msg_open_container(m, 'v', "s");
        if (r >= 0) r = api->msg_append_basic(m, 's', "Vein");
        if (r >= 0) r = api->msg_close_container(m);
    } else if (strcmp(prop, "Status") == 0) {
        r = api->msg_open_container(m, 'v', "s");
        if (r >= 0) r = api->msg_append_basic(m, 's', "Active");
        if (r >= 0) r = api->msg_close_container(m);
    } else if (strcmp(prop, "WindowId") == 0) {
        uint32_t zero = 0;
        r = api->msg_open_container(m, 'v', "u");
        if (r >= 0) r = api->msg_append_basic(m, 'u', &zero);
        if (r >= 0) r = api->msg_close_container(m);
    } else if (strcmp(prop, "ItemIsMenu") == 0) {
        int f = 0;
        r = api->msg_open_container(m, 'v', "b");
        if (r >= 0) r = api->msg_append_basic(m, 'b', &f);
        if (r >= 0) r = api->msg_close_container(m);
    } else if (strcmp(prop, "Menu") == 0) {
        r = api->msg_open_container(m, 'v', "o");
        if (r >= 0) r = api->msg_append_basic(m, 'o', "/MenuBar");
        if (r >= 0) r = api->msg_close_container(m);
    } else if (strcmp(prop, "IconName") == 0 || strcmp(prop, "IconThemePath") == 0 ||
               strcmp(prop, "OverlayIconName") == 0 || strcmp(prop, "AttentionIconName") == 0) {
        r = api->msg_open_container(m, 'v', "s");
        if (r >= 0) r = api->msg_append_basic(m, 's', "");
        if (r >= 0) r = api->msg_close_container(m);
    } else if (strcmp(prop, "IconPixmap") == 0) {
        r = api->msg_open_container(m, 'v', "a(iiay)");
        if (r >= 0) r = append_icon_pixmap_value(t, m);
        if (r >= 0) r = api->msg_close_container(m);
    } else if (strcmp(prop, "ToolTip") == 0) {
        r = api->msg_open_container(m, 'v', "(sa(iiay)ss)");
        if (r >= 0) r = append_tooltip_value(t, m);
        if (r >= 0) r = api->msg_close_container(m);
    } else {
        return -ENOENT;
    }
    if (r < 0) return r;
    if (in_dict) {
        return api->msg_close_container(m);
    }
    return 0;
}

static int sni_handler(sd_bus_message *m, void *userdata, sd_bus_error *ret_error) {
    (void)ret_error;
    LinuxTray *t = (LinuxTray *)userdata;
    SdBusApi *api = &t->api;

    if (api->msg_is_method_call(m, "org.freedesktop.DBus.Introspectable", "Introspect")) {
        return api->reply_method_return(m, "s", SNI_XML) >= 0 ? 1 : -1;
    }
    if (api->msg_is_method_call(m, "org.kde.StatusNotifierItem", "Activate")) {
        push_action(t, TRAY_ACT_ACTIVATE);
        return api->reply_method_return(m, "") >= 0 ? 1 : -1;
    }
    if (api->msg_is_method_call(m, "org.kde.StatusNotifierItem", "SecondaryActivate")) {
        push_action(t, TRAY_ACT_TOGGLE);
        return api->reply_method_return(m, "") >= 0 ? 1 : -1;
    }
    if (api->msg_is_method_call(m, "org.kde.StatusNotifierItem", "ContextMenu") ||
        api->msg_is_method_call(m, "org.kde.StatusNotifierItem", "Scroll")) {
        return api->reply_method_return(m, "") >= 0 ? 1 : -1;
    }
    if (api->msg_is_method_call(m, "org.freedesktop.DBus.Properties", "Get")) {
        const char *iface = NULL, *prop = NULL;
        if (api->msg_read_basic(m, 's', &iface) < 0 || api->msg_read_basic(m, 's', &prop) < 0) {
            return api->reply_method_errorf(m, "org.freedesktop.DBus.Error.InvalidArgs", "bad args");
        }
        if (strcmp(iface, "org.kde.StatusNotifierItem") != 0) {
            return api->reply_method_errorf(m, "org.freedesktop.DBus.Error.UnknownInterface", "unknown iface");
        }
        sd_bus_message *reply = NULL;
        if (api->msg_new_method_return(m, &reply) < 0) return -1;
        int r = append_sni_prop(t, reply, prop, 0);
        if (r < 0) {
            api->msg_unref(reply);
            return api->reply_method_errorf(m, "org.freedesktop.DBus.Error.UnknownProperty", "unknown prop");
        }
        r = api->send(t->bus, reply, NULL);
        api->msg_unref(reply);
        return r >= 0 ? 1 : -1;
    }
    if (api->msg_is_method_call(m, "org.freedesktop.DBus.Properties", "GetAll")) {
        const char *iface = NULL;
        if (api->msg_read_basic(m, 's', &iface) < 0) {
            return api->reply_method_errorf(m, "org.freedesktop.DBus.Error.InvalidArgs", "bad args");
        }
        if (strcmp(iface, "org.kde.StatusNotifierItem") != 0) {
            return api->reply_method_errorf(m, "org.freedesktop.DBus.Error.UnknownInterface", "unknown iface");
        }
        static const char *const props[] = {
            "Category", "Id", "Title", "Status", "WindowId", "ItemIsMenu", "Menu",
            "IconName", "IconThemePath", "OverlayIconName", "AttentionIconName",
            "IconPixmap", "ToolTip",
        };
        sd_bus_message *reply = NULL;
        if (api->msg_new_method_return(m, &reply) < 0) return -1;
        int r = api->msg_open_container(reply, 'a', "{sv}");
        for (size_t i = 0; r >= 0 && i < sizeof(props) / sizeof(props[0]); i++) {
            r = append_sni_prop(t, reply, props[i], 1);
        }
        if (r >= 0) r = api->msg_close_container(reply);
        if (r >= 0) r = api->send(t->bus, reply, NULL);
        api->msg_unref(reply);
        return r >= 0 ? 1 : -1;
    }
    return 0;
}

static int append_menu_props_dict(LinuxTray *t, sd_bus_message *m, int32_t id, const char *league) {
    SdBusApi *api = &t->api;
    int r = api->msg_open_container(m, 'a', "{sv}");
    if (r < 0) return r;
    if (id == 0) {
        r = append_dict_str(api, m, "children-display", "submenu");
    } else if (id == 1) {
        r = append_dict_str(api, m, "label", "Price Check");
        if (r >= 0) r = append_dict_bool(api, m, "enabled", 1);
    } else if (id == 2) {
        r = append_dict_str(api, m, "label", "Economy Search");
        if (r >= 0) r = append_dict_bool(api, m, "enabled", 1);
    } else if (id == 3) {
        r = append_dict_str(api, m, "label", "Toggle Overlay");
        if (r >= 0) r = append_dict_bool(api, m, "enabled", 1);
    } else if (id == 4 || id == 7) {
        r = append_dict_str(api, m, "type", "separator");
    } else if (id == 5) {
        char lbl[192];
        snprintf(lbl, sizeof(lbl), "League: %s", league);
        r = append_dict_str(api, m, "label", lbl);
        if (r >= 0) r = append_dict_bool(api, m, "enabled", 0);
    } else if (id == 6) {
        r = append_dict_str(api, m, "label", "Settings…");
        if (r >= 0) r = append_dict_bool(api, m, "enabled", 1);
    } else if (id == 8) {
        r = append_dict_str(api, m, "label", "Quit Vein");
        if (r >= 0) r = append_dict_bool(api, m, "enabled", 1);
    }
    if (r < 0) return r;
    return api->msg_close_container(m);
}

static int append_menu_node(LinuxTray *t, sd_bus_message *m, int32_t id, const char *league, int with_children) {
    SdBusApi *api = &t->api;
    int r = api->msg_open_container(m, 'r', "ia{sv}av");
    if (r < 0) return r;
    r = api->msg_append_basic(m, 'i', &id);
    if (r < 0) return r;
    r = append_menu_props_dict(t, m, id, league);
    if (r < 0) return r;
    r = api->msg_open_container(m, 'a', "v");
    if (r < 0) return r;
    if (with_children && id == 0) {
        for (int32_t cid = 1; cid <= 8; cid++) {
            r = api->msg_open_container(m, 'v', "(ia{sv}av)");
            if (r >= 0) r = append_menu_node(t, m, cid, league, 0);
            if (r >= 0) r = api->msg_close_container(m);
            if (r < 0) return r;
        }
    }
    r = api->msg_close_container(m);
    if (r < 0) return r;
    return api->msg_close_container(m);
}

static void dispatch_menu_click(LinuxTray *t, int32_t id) {
    switch (id) {
        case 1: push_action(t, TRAY_ACT_PRICE_CHECK); break;
        case 2: push_action(t, TRAY_ACT_ITEM_SEARCH); break;
        case 3: push_action(t, TRAY_ACT_TOGGLE); break;
        case 6: push_action(t, TRAY_ACT_SETTINGS); break;
        case 8: push_action(t, TRAY_ACT_QUIT); break;
        default: break;
    }
}

static int menu_handler(sd_bus_message *m, void *userdata, sd_bus_error *ret_error) {
    (void)ret_error;
    LinuxTray *t = (LinuxTray *)userdata;
    SdBusApi *api = &t->api;

    if (api->msg_is_method_call(m, "org.freedesktop.DBus.Introspectable", "Introspect")) {
        return api->reply_method_return(m, "s", MENU_XML) >= 0 ? 1 : -1;
    }
    if (api->msg_is_method_call(m, "org.freedesktop.DBus.Properties", "Get")) {
        const char *iface = NULL, *prop = NULL;
        if (api->msg_read_basic(m, 's', &iface) < 0 || api->msg_read_basic(m, 's', &prop) < 0) {
            return api->reply_method_errorf(m, "org.freedesktop.DBus.Error.InvalidArgs", "bad args");
        }
        if (strcmp(iface, "com.canonical.dbusmenu") != 0) {
            return api->reply_method_errorf(m, "org.freedesktop.DBus.Error.UnknownInterface", "unknown iface");
        }
        sd_bus_message *reply = NULL;
        if (api->msg_new_method_return(m, &reply) < 0) return -1;
        int r = -ENOENT;
        if (strcmp(prop, "Version") == 0) {
            uint32_t ver = 3;
            r = api->msg_open_container(reply, 'v', "u");
            if (r >= 0) r = api->msg_append_basic(reply, 'u', &ver);
            if (r >= 0) r = api->msg_close_container(reply);
        } else if (strcmp(prop, "TextDirection") == 0) {
            r = api->msg_open_container(reply, 'v', "s");
            if (r >= 0) r = api->msg_append_basic(reply, 's', "ltr");
            if (r >= 0) r = api->msg_close_container(reply);
        } else if (strcmp(prop, "Status") == 0) {
            r = api->msg_open_container(reply, 'v', "s");
            if (r >= 0) r = api->msg_append_basic(reply, 's', "normal");
            if (r >= 0) r = api->msg_close_container(reply);
        } else if (strcmp(prop, "IconThemePath") == 0) {
            r = api->msg_open_container(reply, 'v', "as");
            if (r >= 0) r = api->msg_open_container(reply, 'a', "s");
            if (r >= 0) r = api->msg_close_container(reply);
            if (r >= 0) r = api->msg_close_container(reply);
        }
        if (r < 0) {
            api->msg_unref(reply);
            return api->reply_method_errorf(m, "org.freedesktop.DBus.Error.UnknownProperty", "unknown prop");
        }
        r = api->send(t->bus, reply, NULL);
        api->msg_unref(reply);
        return r >= 0 ? 1 : -1;
    }
    if (api->msg_is_method_call(m, "org.freedesktop.DBus.Properties", "GetAll")) {
        const char *iface = NULL;
        if (api->msg_read_basic(m, 's', &iface) < 0) {
            return api->reply_method_errorf(m, "org.freedesktop.DBus.Error.InvalidArgs", "bad args");
        }
        if (strcmp(iface, "com.canonical.dbusmenu") != 0) {
            return api->reply_method_errorf(m, "org.freedesktop.DBus.Error.UnknownInterface", "unknown iface");
        }
        sd_bus_message *reply = NULL;
        if (api->msg_new_method_return(m, &reply) < 0) return -1;
        int r = api->msg_open_container(reply, 'a', "{sv}");
        if (r >= 0) r = append_dict_u32(api, reply, "Version", 3u);
        if (r >= 0) r = append_dict_str(api, reply, "TextDirection", "ltr");
        if (r >= 0) r = append_dict_str(api, reply, "Status", "normal");
        if (r >= 0) r = append_dict_empty_as(api, reply, "IconThemePath");
        if (r >= 0) r = api->msg_close_container(reply);
        if (r >= 0) r = api->send(t->bus, reply, NULL);
        api->msg_unref(reply);
        return r >= 0 ? 1 : -1;
    }
    if (api->msg_is_method_call(m, "com.canonical.dbusmenu", "GetLayout")) {
        int32_t parent_id = 0, depth = -1;
        if (api->msg_read_basic(m, 'i', &parent_id) < 0 || api->msg_read_basic(m, 'i', &depth) < 0) {
            return api->reply_method_errorf(m, "org.freedesktop.DBus.Error.InvalidArgs", "bad args");
        }
        char league[160];
        uint32_t rev = 1;
        pthread_mutex_lock(&t->mu);
        copy_str_safe(league, sizeof(league), t->league);
        rev = t->revision;
        pthread_mutex_unlock(&t->mu);

        sd_bus_message *reply = NULL;
        if (api->msg_new_method_return(m, &reply) < 0) return -1;
        int r = api->msg_append_basic(reply, 'u', &rev);
        if (r >= 0) r = append_menu_node(t, reply, parent_id, league, parent_id == 0 && depth != 0);
        if (r >= 0) r = api->send(t->bus, reply, NULL);
        api->msg_unref(reply);
        return r >= 0 ? 1 : -1;
    }
    if (api->msg_is_method_call(m, "com.canonical.dbusmenu", "GetGroupProperties")) {
        char league[160];
        pthread_mutex_lock(&t->mu);
        copy_str_safe(league, sizeof(league), t->league);
        pthread_mutex_unlock(&t->mu);

        sd_bus_message *reply = NULL;
        if (api->msg_new_method_return(m, &reply) < 0) return -1;
        int r = api->msg_open_container(reply, 'a', "(ia{sv})");
        if (api->msg_enter_container(m, 'a', "i") > 0) {
            int32_t id = 0;
            while (r >= 0 && api->msg_read_basic(m, 'i', &id) > 0) {
                r = api->msg_open_container(reply, 'r', "ia{sv}");
                if (r >= 0) r = api->msg_append_basic(reply, 'i', &id);
                if (r >= 0) r = append_menu_props_dict(t, reply, id, league);
                if (r >= 0) r = api->msg_close_container(reply);
            }
            api->msg_exit_container(m);
        }
        if (r >= 0) r = api->msg_close_container(reply);
        if (r >= 0) r = api->send(t->bus, reply, NULL);
        api->msg_unref(reply);
        return r >= 0 ? 1 : -1;
    }
    if (api->msg_is_method_call(m, "com.canonical.dbusmenu", "AboutToShow")) {
        int need = 0;
        return api->reply_method_return(m, "b", need) >= 0 ? 1 : -1;
    }
    if (api->msg_is_method_call(m, "com.canonical.dbusmenu", "Event")) {
        int32_t id = 0;
        const char *ev = NULL;
        if (api->msg_read_basic(m, 'i', &id) >= 0 && api->msg_read_basic(m, 's', &ev) >= 0) {
            if (ev && strcmp(ev, "clicked") == 0) {
                dispatch_menu_click(t, id);
            }
        }
        return api->reply_method_return(m, "") >= 0 ? 1 : -1;
    }
    if (api->msg_is_method_call(m, "com.canonical.dbusmenu", "EventGroup")) {
        if (api->msg_enter_container(m, 'a', "(isvu)") > 0) {
            while (api->msg_enter_container(m, 'r', "isvu") > 0) {
                int32_t id = 0;
                const char *ev = NULL;
                if (api->msg_read_basic(m, 'i', &id) >= 0 && api->msg_read_basic(m, 's', &ev) >= 0) {
                    if (ev && strcmp(ev, "clicked") == 0) {
                        dispatch_menu_click(t, id);
                    }
                    api->msg_skip(m, "vu");
                }
                api->msg_exit_container(m);
            }
            api->msg_exit_container(m);
        }
        sd_bus_message *reply = NULL;
        if (api->msg_new_method_return(m, &reply) < 0) return -1;
        int r = api->msg_open_container(reply, 'a', "i");
        if (r >= 0) r = api->msg_close_container(reply);
        if (r >= 0) r = api->send(t->bus, reply, NULL);
        api->msg_unref(reply);
        return r >= 0 ? 1 : -1;
    }
    return 0;
}

static void *tray_thread_main(void *arg) {
    LinuxTray *t = (LinuxTray *)arg;
    SdBusApi *api = &t->api;
    int bus_fd = api->get_fd(t->bus);

    while (!atomic_load(&t->stop)) {
        while (api->process(t->bus, NULL) > 0) {}
        api->flush(t->bus);

        struct pollfd pfds[2];
        pfds[0].fd = bus_fd;
        pfds[0].events = POLLIN;
        pfds[1].fd = t->ctrl_pipe[0];
        pfds[1].events = POLLIN;
        int rc = poll(pfds, 2, 250);
        if (rc < 0 && errno != EINTR) {
            break;
        }
        if (pfds[1].revents & POLLIN) {
            uint8_t drain[32];
            while (read(t->ctrl_pipe[0], drain, sizeof(drain)) > 0) {}
        }
        int do_emit = 0;
        uint32_t rev = 1;
        pthread_mutex_lock(&t->mu);
        if (t->dirty) {
            t->dirty = 0;
            rev = t->revision;
            do_emit = 1;
        }
        pthread_mutex_unlock(&t->mu);
        if (do_emit && !atomic_load(&t->stop)) {
            api->emit_signal(t->bus, "/StatusNotifierItem", "org.kde.StatusNotifierItem", "NewToolTip", "");
            api->emit_signal(t->bus, "/MenuBar", "com.canonical.dbusmenu", "LayoutUpdated", "ui", rev, (int32_t)0);
            api->flush(t->bus);
        }
    }
    return NULL;
}

int64_t vein_platform_linux_tray_start(const char *league, const char *tooltip) {
    LinuxTray *t = (LinuxTray *)calloc(1, sizeof(LinuxTray));
    if (!t) return 0;
    t->ctrl_pipe[0] = t->ctrl_pipe[1] = -1;
    t->action_pipe[0] = t->action_pipe[1] = -1;
    t->revision = 1;
    pthread_mutex_init(&t->mu, NULL);
    copy_str_safe(t->league, sizeof(t->league), league && league[0] ? league : "Standard");
    copy_str_safe(t->tooltip, sizeof(t->tooltip), tooltip && tooltip[0] ? tooltip : "Vein");
    render_vein_argb32(t->icon32, 32u);
    render_vein_argb32(t->icon64, 64u);

    if (load_sdbus(&t->api) != 0) goto fail;
    if (make_nb_pipe(t->ctrl_pipe) != 0) goto fail;
    if (make_nb_pipe(t->action_pipe) != 0) goto fail;
    if (t->api.open_user(&t->bus) < 0 || !t->bus) goto fail;

    unsigned int seq = atomic_fetch_add(&g_tray_counter, 1u) + 1u;
    snprintf(t->bus_name, sizeof(t->bus_name), "org.kde.StatusNotifierItem-%ld-%u", (long)getpid(), seq);

    if (t->api.add_object(t->bus, &t->sni_slot, "/StatusNotifierItem", sni_handler, t) < 0) goto fail;
    if (t->api.add_object(t->bus, &t->menu_slot, "/MenuBar", menu_handler, t) < 0) goto fail;
    if (t->api.request_name(t->bus, t->bus_name, 0) < 0) goto fail;

    sd_bus_error err = { 0, 0, 0 };
    sd_bus_message *reply = NULL;
    (void)t->api.call_method(
        t->bus,
        "org.kde.StatusNotifierWatcher",
        "/StatusNotifierWatcher",
        "org.kde.StatusNotifierWatcher",
        "RegisterStatusNotifierItem",
        &err,
        &reply,
        "s",
        t->bus_name
    );
    if (reply) t->api.msg_unref(reply);
    t->api.flush(t->bus);

    if (pthread_create(&t->thread, NULL, tray_thread_main, t) != 0) goto fail;
    return (int64_t)(intptr_t)t;

fail:
    if (t->sni_slot) t->api.slot_unref(t->sni_slot);
    if (t->menu_slot) t->api.slot_unref(t->menu_slot);
    if (t->bus) t->api.unref(t->bus);
    if (t->api.lib) dlclose(t->api.lib);
    if (t->ctrl_pipe[0] >= 0) close(t->ctrl_pipe[0]);
    if (t->ctrl_pipe[1] >= 0) close(t->ctrl_pipe[1]);
    if (t->action_pipe[0] >= 0) close(t->action_pipe[0]);
    if (t->action_pipe[1] >= 0) close(t->action_pipe[1]);
    pthread_mutex_destroy(&t->mu);
    free(t);
    return 0;
}

int32_t vein_platform_linux_tray_fd(int64_t handle) {
    if (handle == 0) return -1;
    LinuxTray *t = (LinuxTray *)(intptr_t)handle;
    return t->action_pipe[0];
}

int32_t vein_platform_linux_tray_poll(int64_t handle) {
    if (handle == 0) return 0;
    LinuxTray *t = (LinuxTray *)(intptr_t)handle;
    uint8_t b = 0;
    ssize_t n = read(t->action_pipe[0], &b, 1);
    return n == 1 ? (int32_t)b : 0;
}

void vein_platform_linux_tray_update(int64_t handle, const char *league, const char *tooltip) {
    if (handle == 0) return;
    LinuxTray *t = (LinuxTray *)(intptr_t)handle;
    pthread_mutex_lock(&t->mu);
    if (league && league[0]) copy_str_safe(t->league, sizeof(t->league), league);
    if (tooltip && tooltip[0]) copy_str_safe(t->tooltip, sizeof(t->tooltip), tooltip);
    t->revision++;
    t->dirty = 1;
    pthread_mutex_unlock(&t->mu);
    uint8_t wake = 1;
    ssize_t n;
    do {
        n = write(t->ctrl_pipe[1], &wake, 1);
    } while (n < 0 && errno == EINTR);
}

void vein_platform_linux_tray_close(int64_t handle) {
    if (handle == 0) return;
    LinuxTray *t = (LinuxTray *)(intptr_t)handle;
    atomic_store(&t->stop, 1);
    uint8_t wake = 1;
    ssize_t n;
    do {
        n = write(t->ctrl_pipe[1], &wake, 1);
    } while (n < 0 && errno == EINTR);
    pthread_join(t->thread, NULL);
    if (t->sni_slot) t->api.slot_unref(t->sni_slot);
    if (t->menu_slot) t->api.slot_unref(t->menu_slot);
    if (t->bus) t->api.unref(t->bus);
    if (t->api.lib) dlclose(t->api.lib);
    if (t->ctrl_pipe[0] >= 0) close(t->ctrl_pipe[0]);
    if (t->ctrl_pipe[1] >= 0) close(t->ctrl_pipe[1]);
    if (t->action_pipe[0] >= 0) close(t->action_pipe[0]);
    if (t->action_pipe[1] >= 0) close(t->action_pipe[1]);
    pthread_mutex_destroy(&t->mu);
    free(t);
}

int32_t vein_platform_linux_notify(const char *summary, const char *body, int32_t timeout_ms) {
    void *lib = dlopen("libsystemd.so.0", RTLD_LAZY | RTLD_LOCAL);
    if (!lib) {
        lib = dlopen("/run/current-system/sw/lib/libsystemd.so.0", RTLD_LAZY | RTLD_LOCAL);
    }
    if (!lib) return 0;

    int (*open_user)(sd_bus **ret) = NULL;
    sd_bus *(*unref)(sd_bus *bus) = NULL;
    int (*msg_new_method_call)(sd_bus *bus, sd_bus_message **m, const char *dest, const char *path,
                               const char *iface, const char *member) = NULL;
    int (*msg_append_basic)(sd_bus_message *m, char type, const void *p) = NULL;
    int (*msg_open_container)(sd_bus_message *m, char type, const char *contents) = NULL;
    int (*msg_close_container)(sd_bus_message *m) = NULL;
    int (*call)(sd_bus *bus, sd_bus_message *m, uint64_t usec, sd_bus_error *ret_error, sd_bus_message **reply) = NULL;
    sd_bus_message *(*msg_unref)(sd_bus_message *m) = NULL;
    void (*error_free)(sd_bus_error *e) = NULL;

#define LOAD_N(field, sym) \
    do { \
        void *_p = dlsym(lib, sym); \
        if (!_p) { dlclose(lib); return 0; } \
        memcpy(&(field), &_p, sizeof(_p)); \
    } while (0)

    LOAD_N(open_user, "sd_bus_open_user");
    LOAD_N(unref, "sd_bus_unref");
    LOAD_N(msg_new_method_call, "sd_bus_message_new_method_call");
    LOAD_N(msg_append_basic, "sd_bus_message_append_basic");
    LOAD_N(msg_open_container, "sd_bus_message_open_container");
    LOAD_N(msg_close_container, "sd_bus_message_close_container");
    LOAD_N(call, "sd_bus_call");
    LOAD_N(msg_unref, "sd_bus_message_unref");
    LOAD_N(error_free, "sd_bus_error_free");
#undef LOAD_N

    sd_bus *bus = NULL;
    sd_bus_message *msg = NULL;
    sd_bus_message *reply = NULL;
    sd_bus_error err = { 0, 0, 0 };
    int32_t ok = 0;

    if (open_user(&bus) < 0 || !bus) goto done;
    if (msg_new_method_call(
            bus,
            &msg,
            "org.freedesktop.Notifications",
            "/org/freedesktop/Notifications",
            "org.freedesktop.Notifications",
            "Notify") < 0 || !msg) {
        goto done;
    }

    const char *app_name = "Vein";
    uint32_t replaces_id = 0;
    const char *app_icon = "vein";
    const char *sum = (summary && summary[0]) ? summary : "Vein";
    const char *txt = body ? body : "";
    int32_t expire = timeout_ms > 0 ? timeout_ms : 2500;

    if (msg_append_basic(msg, 's', app_name) < 0) goto done;
    if (msg_append_basic(msg, 'u', &replaces_id) < 0) goto done;
    if (msg_append_basic(msg, 's', app_icon) < 0) goto done;
    if (msg_append_basic(msg, 's', sum) < 0) goto done;
    if (msg_append_basic(msg, 's', txt) < 0) goto done;
    if (msg_open_container(msg, 'a', "s") < 0) goto done;
    if (msg_close_container(msg) < 0) goto done;
    if (msg_open_container(msg, 'a', "{sv}") < 0) goto done;
    if (msg_close_container(msg) < 0) goto done;
    if (msg_append_basic(msg, 'i', &expire) < 0) goto done;

    int r = call(bus, msg, 1000000ULL, &err, &reply);
    if (r >= 0) {
        ok = 1;
    }

done:
    if (reply) msg_unref(reply);
    if (msg) msg_unref(msg);
    error_free(&err);
    if (bus) unref(bus);
    dlclose(lib);
    return ok;
}

#else

#include <stdint.h>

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

#endif
