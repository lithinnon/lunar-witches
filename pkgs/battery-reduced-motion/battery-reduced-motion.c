/*
 * battery-reduced-motion: Event-driven UPower -> dconf/XDG-Portal reduced-motion daemon.
 *
 * Watches org.freedesktop.UPower's OnBattery property over the system D-Bus using
 * sd-bus (blocking kernel ppoll, 0.00 Hz idle wakeups, <1 MiB RSS, ADR 0019).
 * On battery, enables reduced motion globally for Chromium/Electron/GTK/libadwaita:
 *   - /org/gnome/desktop/a11y/interface/reduced-motion -> 'reduce' (XDG Portal 1)
 *   - /org/gnome/desktop/interface/enable-animations   -> false
 * On AC power, restores 'no-preference' (XDG Portal 0) and true.
 */

#define _GNU_SOURCE
#include <errno.h>
#include <signal.h>
#include <spawn.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <systemd/sd-bus.h>

#ifndef DCONF_BIN
#define DCONF_BIN "/run/current-system/sw/bin/dconf"
#endif

extern char **environ;

static volatile sig_atomic_t g_stop = 0;
static int g_last_state = -1; /* -1 = uninitialized, 0 = AC, 1 = battery */

static void handle_signal(int sig) {
    (void)sig;
    g_stop = 1;
}

static int run_dconf_write(const char *key, const char *val) {
    char *const argv[] = {
        (char *)DCONF_BIN,
        (char *)"write",
        (char *)key,
        (char *)val,
        NULL,
    };

    pid_t pid = 0;
    int rc = posix_spawn(&pid, DCONF_BIN, NULL, NULL, argv, environ);
    if (rc != 0) {
        fprintf(stderr, "battery-reduced-motion: posix_spawn(%s %s %s): %s\n",
                DCONF_BIN, key, val, strerror(rc));
        return -rc;
    }

    int status = 0;
    while (waitpid(pid, &status, 0) < 0) {
        if (errno == EINTR) {
            continue;
        }
        fprintf(stderr, "battery-reduced-motion: waitpid failed: %s\n", strerror(errno));
        return -errno;
    }

    if (!WIFEXITED(status) || WEXITSTATUS(status) != 0) {
        fprintf(stderr, "battery-reduced-motion: dconf write %s %s failed (status=%d)\n",
                key, val, status);
        return -EIO;
    }

    return 0;
}

static void apply_power_state(bool on_battery) {
    int state = on_battery ? 1 : 0;
    if (state == g_last_state) {
        return;
    }

    const char *motion = on_battery ? "'reduce'" : "'no-preference'";
    const char *anim = on_battery ? "false" : "true";

    int r1 = run_dconf_write("/org/gnome/desktop/a11y/interface/reduced-motion", motion);
    int r2 = run_dconf_write("/org/gnome/desktop/interface/enable-animations", anim);
    if (r1 == 0 && r2 == 0) {
        g_last_state = state;
        fprintf(stderr, "battery-reduced-motion: power=%s -> reduced-motion=%s enable-animations=%s\n",
                on_battery ? "battery" : "ac", motion, anim);
    }
}

static int sync_from_upower(sd_bus *bus) {
    sd_bus_error err = SD_BUS_ERROR_NULL;
    int on_battery = 0;
    int r = sd_bus_get_property_trivial(
        bus,
        "org.freedesktop.UPower",
        "/org/freedesktop/UPower",
        "org.freedesktop.UPower",
        "OnBattery",
        &err,
        'b',
        &on_battery);
    if (r < 0) {
        fprintf(stderr, "battery-reduced-motion: failed to read UPower OnBattery: %s\n",
                err.message ? err.message : strerror(-r));
        sd_bus_error_free(&err);
        return r;
    }
    sd_bus_error_free(&err);

    apply_power_state(on_battery != 0);
    return 0;
}

static int on_properties_changed(sd_bus_message *m, void *userdata, sd_bus_error *ret_error) {
    (void)ret_error;
    sd_bus *bus = (sd_bus *)userdata;
    const char *iface = NULL;
    int r = sd_bus_message_read(m, "s", &iface);
    if (r < 0 || !iface || strcmp(iface, "org.freedesktop.UPower") != 0) {
        return 0;
    }

    r = sd_bus_message_enter_container(m, 'a', "{sv}");
    if (r < 0) {
        return 0;
    }

    bool handled = false;
    while ((r = sd_bus_message_enter_container(m, 'e', "sv")) > 0) {
        const char *prop = NULL;
        r = sd_bus_message_read(m, "s", &prop);
        if (r < 0) {
            break;
        }
        if (prop && strcmp(prop, "OnBattery") == 0) {
            int on_battery = 0;
            r = sd_bus_message_enter_container(m, 'v', "b");
            if (r >= 0) {
                if (sd_bus_message_read(m, "b", &on_battery) >= 0) {
                    apply_power_state(on_battery != 0);
                    handled = true;
                }
                sd_bus_message_exit_container(m);
            }
        } else {
            sd_bus_message_skip(m, "v");
        }
        sd_bus_message_exit_container(m);
    }
    sd_bus_message_exit_container(m);

    if (!handled && sd_bus_message_enter_container(m, 'a', "s") >= 0) {
        const char *inv = NULL;
        while (sd_bus_message_read(m, "s", &inv) > 0) {
            if (inv && strcmp(inv, "OnBattery") == 0) {
                sync_from_upower(bus);
                break;
            }
        }
        sd_bus_message_exit_container(m);
    }

    return 0;
}

static int on_upower_name_owner_changed(sd_bus_message *m, void *userdata, sd_bus_error *ret_error) {
    (void)ret_error;
    sd_bus *bus = (sd_bus *)userdata;
    const char *name = NULL, *old_owner = NULL, *new_owner = NULL;
    if (sd_bus_message_read(m, "sss", &name, &old_owner, &new_owner) >= 0) {
        if (new_owner && new_owner[0] != '\0') {
            sync_from_upower(bus);
        }
    }
    return 0;
}

int main(void) {
    struct sigaction sa;
    memset(&sa, 0, sizeof(sa));
    sa.sa_handler = handle_signal;
    sigemptyset(&sa.sa_mask);
    /* No SA_RESTART so sd_bus_wait wakes immediately with -EINTR on SIGTERM/SIGINT. */
    sigaction(SIGTERM, &sa, NULL);
    sigaction(SIGINT, &sa, NULL);

    sd_bus *bus = NULL;
    int r = sd_bus_open_system(&bus);
    if (r < 0) {
        fprintf(stderr, "battery-reduced-motion: sd_bus_open_system failed: %s\n", strerror(-r));
        return 1;
    }

    sd_bus_slot *prop_slot = NULL;
    sd_bus_slot *owner_slot = NULL;

    r = sd_bus_add_match(
        bus,
        &prop_slot,
        "type='signal',sender='org.freedesktop.UPower',path='/org/freedesktop/UPower',"
        "interface='org.freedesktop.DBus.Properties',member='PropertiesChanged',"
        "arg0='org.freedesktop.UPower'",
        on_properties_changed,
        bus);
    if (r < 0) {
        fprintf(stderr, "battery-reduced-motion: failed to subscribe to PropertiesChanged: %s\n",
                strerror(-r));
        sd_bus_unref(bus);
        return 1;
    }

    r = sd_bus_add_match(
        bus,
        &owner_slot,
        "type='signal',sender='org.freedesktop.DBus',path='/org/freedesktop/DBus',"
        "interface='org.freedesktop.DBus',member='NameOwnerChanged',"
        "arg0='org.freedesktop.UPower'",
        on_upower_name_owner_changed,
        bus);
    if (r < 0) {
        fprintf(stderr, "battery-reduced-motion: failed to subscribe to NameOwnerChanged: %s\n",
                strerror(-r));
        sd_bus_slot_unref(prop_slot);
        sd_bus_unref(bus);
        return 1;
    }

    /* Initial reconciliation on login/startup. */
    (void)sync_from_upower(bus);

    while (!g_stop) {
        r = sd_bus_process(bus, NULL);
        if (r < 0) {
            if (r == -EINTR) {
                continue;
            }
            fprintf(stderr, "battery-reduced-motion: sd_bus_process failed: %s\n", strerror(-r));
            break;
        }
        if (r > 0) {
            continue;
        }

        r = sd_bus_wait(bus, UINT64_MAX);
        if (r < 0 && r != -EINTR) {
            fprintf(stderr, "battery-reduced-motion: sd_bus_wait failed: %s\n", strerror(-r));
            break;
        }
    }

    sd_bus_slot_unref(owner_slot);
    sd_bus_slot_unref(prop_slot);
    sd_bus_unref(bus);
    return g_stop ? 0 : 1;
}
