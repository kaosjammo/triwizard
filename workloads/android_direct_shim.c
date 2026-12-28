// Hangover Wine under the Android shell account. Loaded only by glibc's
// --preload option, never into the Android shell or the static supervisor.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <spawn.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <unistd.h>

#define ROOT "/data/local/tmp/triwizard"
#define SYS ROOT "/sys"
#define LIB SYS "/usr/lib/aarch64-linux-gnu"
#define UNIX SYS "/usr/lib/wine/aarch64-unix"
#define WINE SYS "/usr/bin/wine"
#define SERVER SYS "/usr/bin/wineserver"
#define LOADER LIB "/ld-linux-aarch64.so.1"
#define SHIM ROOT "/bin/libtriwizard_android.so"
#define NEXT(fn) ((__typeof__(&fn))dlsym(RTLD_NEXT, #fn))

static bool starts(const char *s, const char *prefix) {
    return strncmp(s, prefix, strlen(prefix)) == 0;
}

// Wine uses a compiled-in /tmp even when TMPDIR is set.
static const char *translate(const char *path, char buf[PATH_MAX]) {
    const char *base;
    if (!strcmp(path, "/tmp") || starts(path, "/tmp/")) {
        base = getenv("TMPDIR");
        if (!base || !starts(base, ROOT "/runs/"))
            return "";
        path += 4;
    } else if (starts(path, "/usr/share/wine") || starts(path, "/usr/lib/wine") ||
               starts(path, "/usr/bin/wine")) {
        base = SYS;
    } else
        return path;
    if (snprintf(buf, PATH_MAX, "%s%s", base, path) >= PATH_MAX)
        return "";
    return buf;
}

#define PATH_CALL(fn, args, call)                                                                  \
    int fn args {                                                                                  \
        char buf[PATH_MAX];                                                                        \
        return NEXT(fn) call;                                                                      \
    }
PATH_CALL(chdir, (const char *p), (translate(p, buf)))
PATH_CALL(mkdir, (const char *p, mode_t mode), (translate(p, buf), mode))
PATH_CALL(rmdir, (const char *p), (translate(p, buf)))
PATH_CALL(unlink, (const char *p), (translate(p, buf)))
PATH_CALL(access, (const char *p, int mode), (translate(p, buf), mode))

int openat(int dir, const char *p, int flags, ...) {
    char buf[PATH_MAX];
    mode_t mode = 0;
    if (__OPEN_NEEDS_MODE(flags)) {
        va_list ap;
        va_start(ap, flags);
        mode = va_arg(ap, mode_t);
        va_end(ap);
    }
    // In a dedicated snapshot launch, hold the exit-save writer briefly so
    // even a 20-tick game can be sampled before Wine tears down its mappings.
    if ((flags & O_CREAT) && strcasestr(p, "exit.sav") && getenv("TW_SNAPSHOT")) {
        int saved = errno;
        const char *tmp = getenv("TMPDIR");
        if (tmp && starts(tmp, ROOT "/runs/") &&
            snprintf(buf, sizeof buf, "%s/tw-freeze", tmp) < PATH_MAX) {
            int fd = NEXT(openat)(AT_FDCWD, buf, O_CREAT | O_EXCL | O_WRONLY, 0600);
            if (fd >= 0) {
                close(fd);
                for (int i = 0; i < 500 && !access(buf, F_OK); i++) usleep(10000);
            }
        }
        errno = saved;
    }
    return NEXT(openat)(dir, translate(p, buf), flags, mode);
}
int open(const char *p, int flags, ...) {
    mode_t mode = 0;
    if (__OPEN_NEEDS_MODE(flags)) {
        va_list ap;
        va_start(ap, flags);
        mode = va_arg(ap, mode_t);
        va_end(ap);
    }
    return openat(AT_FDCWD, p, flags, mode);
}

// The AArch64 glibc ABI uses the same layout for both file offset sizes.
__asm__(".global open64\n.set open64,open\n.global openat64\n.set openat64,openat");

char *realpath(const char *p, char *out) {
    char buf[PATH_MAX];
    const char *exe = getenv("TRIWIZARD_FAKE_EXE");
    if (exe && !strcmp(p, "/proc/self/exe"))
        p = exe;
    return NEXT(realpath)(translate(p, buf), out);
}

ssize_t readlink(const char *p, char *out, size_t size) {
    const char *exe = getenv("TRIWIZARD_FAKE_EXE");
    if (exe && !strcmp(p, "/proc/self/exe")) {
        if (!size) {
            errno = EINVAL;
            return -1;
        }
        size_t n = strnlen(exe, size);
        memcpy(out, exe, n);
        return n;
    }
    char buf[PATH_MAX];
    return NEXT(readlink)(translate(p, buf), out, size);
}

// Both ends use the lane-relative path as an abstract socket name. Strip
// the common root to leave space for the longest engine and inode names.
static bool server_socket(int dir, const char *p, struct sockaddr_un *addr) {
    char full[PATH_MAX], cwd[PATH_MAX];
    if (*p != '/') {
        if (dir != AT_FDCWD || !getcwd(cwd, sizeof cwd) ||
            snprintf(full, sizeof full, "%s/%s", cwd, p) >= PATH_MAX)
            return false;
        p = full;
    }
    const char *tmp = getenv("TMPDIR");
    if (!tmp || !starts(tmp, ROOT "/runs/") || !starts(p, tmp) ||
        !starts(p + strlen(tmp), "/.wine-2000/server-") || strcmp(strrchr(p, '/'), "/socket"))
        return false;
    const char *name = p + strlen(ROOT);
    if (strlen(name) >= sizeof addr->sun_path - 1)
        return false;
    addr->sun_family = AF_UNIX;
    addr->sun_path[0] = 0;
    strcpy(addr->sun_path + 1, name);
    return true;
}

int fstatat(int dir, const char *p, struct stat *st, int flags) {
    char buf[PATH_MAX];
    p = translate(p, buf);
    int rc = NEXT(fstatat)(dir, p, st, flags);
    struct sockaddr_un addr;
    if (rc && errno == ENOENT && server_socket(dir, p, &addr)) {
        memset(st, 0, sizeof *st);
        st->st_mode = S_IFSOCK | 0700;
        st->st_uid = getuid();
        return 0;
    }
    return rc;
}
int stat(const char *p, struct stat *st) { return fstatat(AT_FDCWD, p, st, 0); }
int lstat(const char *p, struct stat *st) { return fstatat(AT_FDCWD, p, st, AT_SYMLINK_NOFOLLOW); }
__asm__(".global stat64\n.set stat64,stat\n.global lstat64\n.set lstat64,lstat\n.global "
        "fstatat64\n.set fstatat64,fstatat");

static int wine_socket(int fd, const struct sockaddr *sa, socklen_t len, bool listen_side) {
    struct sockaddr_un local = {0};
    const size_t off = offsetof(struct sockaddr_un, sun_path);
    if (sa && len > off && len <= sizeof local && sa->sa_family == AF_UNIX) {
        char path[sizeof local.sun_path + 1] = {0}, buf[PATH_MAX];
        memcpy(path, (const char *)sa + off, len - off);
        if (*path && server_socket(AT_FDCWD, translate(path, buf), &local)) {
            sa = (const struct sockaddr *)&local;
            len = off + 1 + strlen(local.sun_path + 1);
        }
    }
    return listen_side ? NEXT(bind)(fd, sa, len) : NEXT(connect)(fd, sa, len);
}
int bind(int fd, const struct sockaddr *sa, socklen_t len) {
    return wine_socket(fd, sa, len, true);
}
int connect(int fd, const struct sockaddr *sa, socklen_t len) {
    return wine_socket(fd, sa, len, false);
}

// Only handle readable, private PE sections from this deployment. Wine
// owns the mapping while loading an image. Preserve complete pages.
static bool private_pe(uintptr_t start, size_t size, char name[80]) {
    FILE *maps = fopen("/proc/self/maps", "re");
    if (!maps)
        return false;
    char line[PATH_MAX + 256], perms[5];
    unsigned long lo, hi;
    bool ok = false;
    while (fgets(line, sizeof line, maps)) {
        if (sscanf(line, "%lx-%lx %4s", &lo, &hi, perms) != 3 || start < lo || start >= hi)
            continue;
        char *path = strchr(line, '/');
        if (path && size <= hi - start && perms[0] == 'r' && perms[3] == 'p' &&
            (starts(path, SYS "/usr/lib/wine/") || starts(path, ROOT "/runs/")) &&
            (strcasestr(path, ".dll\n") || strcasestr(path, ".exe\n") ||
             strcasestr(path, ".drv\n") || strcasestr(path, ".sys\n") ||
             strcasestr(path, ".acm\n") || strcasestr(path, ".ax\n"))) {
            ok = true;
            if (getenv("TW_SNAPSHOT") || getenv("TW_RECORD")) {
                snprintf(name, 80, "tw-pe:%.72s", strrchr(path, '/') + 1);
                name[strcspn(name, "\n")] = 0;
            }
        }
        break;
    }
    fclose(maps);
    return ok;
}

int mprotect(void *base, size_t size, int prot) {
    int (*protect)(void *, size_t, int) = NEXT(mprotect);
    int rc = protect(base, size, prot);
    if (!rc || errno != EACCES || !(prot & PROT_EXEC) || !size)
        return rc;
    size_t page = sysconf(_SC_PAGESIZE);
    if (size > SIZE_MAX - (page - 1)) {
        errno = EACCES;
        return -1;
    }
    size = (size + page - 1) & ~(page - 1);
    char name[80] = {0};
    if (!private_pe((uintptr_t)base, size, name)) {
        errno = EACCES;
        return -1;
    }
    int flags = MAP_PRIVATE | MAP_ANONYMOUS;
    char *copy = mmap(NULL, size, PROT_READ | PROT_WRITE, flags, -1, 0);
    if (copy == MAP_FAILED)
        return -1;
    memcpy(copy, base, size);
    if (mmap(base, size, PROT_READ | PROT_WRITE, flags | MAP_FIXED, -1, 0) != MAP_FAILED) {
        memcpy(base, copy, size);
        __builtin___clear_cache((char *)base, (char *)base + size);
        if (*name) {
            // PR_SET_VMA / PR_SET_VMA_ANON_NAME, optional on older kernels.
            prctl(0x53564d41, 0, base, size, name);
        }
        rc = protect(base, size, prot);
    }
    int error = errno;
    munmap(copy, size);
    errno = error;
    return rc;
}

// Wine's static preloader takes the real Wine loader as its first argument.
// Keep explicit child environments, including WINEPREFIX and HODLL64.
static const char *wine_program(const char *path) {
    if (!strcmp(path, "wine") || !strcmp(path, "/usr/bin/wine") || !strcmp(path, WINE))
        return WINE;
    if (!strcmp(path, UNIX "/wine") || !strcmp(path, "/usr/lib/wine/aarch64-unix/wine"))
        return UNIX "/wine";
    if (!strcmp(path, "wineserver") || !strcmp(path, "/usr/bin/wineserver") ||
        !strcmp(path, SERVER) || !strcmp(path, ROOT "/bin/wineserver"))
        return SERVER;
    return NULL;
}

static int launch(const char *path, char *const argv[], char *const env[], bool search, bool spawn,
                  pid_t *pid, const posix_spawn_file_actions_t *actions,
                  const posix_spawnattr_t *attr) {
    const char *exe = wine_program(path);
    if (!strcmp(path, UNIX "/wine-preloader") ||
        !strcmp(path, "/usr/lib/wine/aarch64-unix/wine-preloader")) {
        if (argv[0] && argv[1])
            exe = wine_program(argv[1]);
        if (!exe) {
            errno = ENOENT;
            return spawn ? ENOENT : -1;
        }
        ++argv;
    }
    if (!exe) {
        if (spawn)
            return (search ? NEXT(posix_spawnp) : NEXT(posix_spawn))(pid, path, actions, attr, argv,
                                                                     env);
        return (search ? NEXT(execvpe) : NEXT(execve))(path, argv, env);
    }
    size_t argc = 0, count = 0;
    while (argv[argc])
        ++argc;
    while (env && env[count])
        ++count;
    char **args = calloc(argc + count + 13, sizeof *args);
    if (!args)
        return spawn ? ENOMEM : -1;
    char **newenv = args + argc + 10;
    char fake[PATH_MAX];
    snprintf(fake, sizeof fake, "TRIWIZARD_FAKE_EXE=%s", exe);
    size_t n = 0;
    for (size_t i = 0; i < count; i++) {
        if (!starts(env[i], "TRIWIZARD_FAKE_EXE=") && !starts(env[i], "WINELOADERNOEXEC="))
            newenv[n++] = env[i];
    }
    newenv[n++] = fake;
    newenv[n] = "WINELOADERNOEXEC=1";
    char *head[] = {
        LOADER,           "--preload",  SHIM,       "--argv0", argv[0] ? argv[0] : (char *)exe,
        "--library-path", LIB ":" UNIX, (char *)exe};
    memcpy(args, head, sizeof head);
    for (size_t i = 1; i < argc; i++)
        args[i + 7] = argv[i];
    int rc = spawn ? NEXT(posix_spawn)(pid, LOADER, actions, attr, args, newenv)
                   : NEXT(execve)(LOADER, args, newenv);
    int error = errno;
    free(args);
    errno = error;
    return rc;
}
int execve(const char *p, char *const a[], char *const e[]) {
    return launch(p, a, e, false, false, NULL, NULL, NULL);
}
int execvpe(const char *p, char *const a[], char *const e[]) {
    return launch(p, a, e, true, false, NULL, NULL, NULL);
}
int execv(const char *p, char *const a[]) { return execve(p, a, environ); }
int execvp(const char *p, char *const a[]) { return execvpe(p, a, environ); }
int posix_spawn(pid_t *id, const char *p, const posix_spawn_file_actions_t *fa,
                const posix_spawnattr_t *attr, char *const a[], char *const e[]) {
    return launch(p, a, e, false, true, id, fa, attr);
}
int posix_spawnp(pid_t *id, const char *p, const posix_spawn_file_actions_t *fa,
                 const posix_spawnattr_t *attr, char *const a[], char *const e[]) {
    return launch(p, a, e, true, true, id, fa, attr);
}
