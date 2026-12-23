// Times the echo of a key in several builds of ph and in tmux, turn by turn,
// the way `make bench` does: from writing "%" to the client's pty until "%"
// comes out of it, after 15 ms of quiet.
//
//   echo [-n KEYS] [-r] [-b PANES] [-q MS] [-T TRACE.dylib -o OUT.tsv] NAME=PH_BINARY... tmux=TMUX_BINARY
//
// -r types into a program in raw mode that echoes by itself, as a shell's line
// editor or an agent does; without it the pane runs cat and the kernel echoes.
// -b opens that many more tabs first. -q is the quiet time before each key.
// VAR=... of the caller's environment reach every daemon and client.
// Run from the worktree root: everything it writes goes under ./tmp.
#include "trace.h"
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <termios.h>
#include <time.h>
#include <unistd.h>
#include <util.h>

#define MAXM 12
struct mux { char name[64], bin[600], sock[104], dir[600]; int tmux, pty; pid_t client, daemon; double *v; };
static struct mux M[MAXM];
static int nm, quiet = 15;
static char *dylib, cwd[400], self[700];
static struct trace *T;

static uint64_t now(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW); }
static void ms(int n) { usleep(n * 1000); }
static void die(const char *w) { fprintf(stderr, "echo: %s: %s\n", w, strerror(errno)); exit(1); }

static void env(struct mux *m, const char *role) {
    char b[1300];
    unsetenv("TMUX"), unsetenv("TMUX_PANE"), unsetenv("PH_PANE"), unsetenv("PH_SHADER");
    setenv("PH_SOCK", m->sock, 1), setenv("PH_DIR", m->dir, 1), setenv("PH_STORES", m->dir, 1);
    setenv("PH_DEFAULT_CMD", "/bin/cat", 1), setenv("TERM", "xterm-256color", 1), setenv("LANG", "en_US.UTF-8", 1);
    snprintf(b, sizeof b, "%s/banners", m->dir), setenv("PH_NOTIFY_DRY", b, 1);
    setenv("CLAUDE_CONFIG_DIR", m->dir, 1), setenv("CODEX_HOME", m->dir, 1);
    if (dylib) {
        snprintf(b, sizeof b, "%s/tmp/eg.trace", cwd);
        setenv("EG_TRACE", b, 1), setenv("EG_ROLE", role, 1), setenv("DYLD_INSERT_LIBRARIES", dylib, 1);
    }
}
static pid_t run(struct mux *m, const char *role, char **argv, int wait) {
    pid_t p = fork();
    if (!p) {
        env(m, role);
        int f = open("tmp/eg.err", O_WRONLY | O_CREAT | O_APPEND, 0600), z = open("/dev/null", O_RDONLY);
        dup2(z, 0), dup2(f, 1), dup2(f, 2);
        execv(argv[0], argv), _exit(127);
    }
    if (wait) { int s; waitpid(p, &s, 0); return s; }
    return p;
}
static void stop(void) {
    for (int i = 0; i < nm; i++) {
        struct mux *m = &M[i];
        if (m->client > 0) kill(m->client, SIGKILL), waitpid(m->client, 0, 0);
        if (m->tmux) { char *a[] = {m->bin, "-S", m->sock, "kill-server", 0}; run(m, "x", a, 1); }
        else if (m->daemon > 0) { kill(m->daemon, SIGTERM); waitpid(m->daemon, 0, 0); }
        char b[200]; unlink(m->sock); snprintf(b, sizeof b, "%s.lock", m->sock); unlink(b);
        m->client = m->daemon = 0;
    }
}
static void sig(int s) { stop(); _exit(128 + s); }

// Read what the client drew until `want` came or `t` ms passed without a byte.
static int until(struct mux *m, const char *want, int t) {
    static char b[1 << 20]; size_t n = 0;
    for (;;) {
        struct pollfd p = {m->pty, POLLIN, 0};
        if (poll(&p, 1, t) <= 0) return 0;
        ssize_t r = read(m->pty, b + n, sizeof b - n - 1);
        if (r <= 0) die("the client left");
        b[n + r] = 0;
        if (memmem(b + n, r, "\033[c", 3)) write(m->pty, "\033[?62;22c", 9);
        if (want && memmem(b, n + r, want, strlen(want))) return 1;
        n += r;
        if (n > sizeof b / 2) n = 0;
    }
}
static int cmp(const void *a, const void *b) { double x = *(double *)a, y = *(double *)b; return (x > y) - (x < y); }
static double at(double *v, int n, double p) { return v[(int)((n - 1) * p + .5)]; }

static int raw(void) { // the raw program
    struct termios t; tcgetattr(0, &t); cfmakeraw(&t); tcsetattr(0, TCSANOW, &t);
    write(1, "READY\r\n", 7);
    char b[256]; ssize_t n;
    while ((n = read(0, b, sizeof b)) > 0) { if (b[0] == 0x7f) write(1, "\b \b", 3); else write(1, b, n); }
    return 0;
}
int main(int c, char **v) {
    if (c > 1 && !strcmp(v[1], "rawcat")) return raw();
    int n = 200, israw = 0, more = 0, o; char *out = 0;
    while ((o = getopt(c, v, "n:rb:q:T:o:")) != -1) {
        if (o == 'n') n = atoi(optarg);
        if (o == 'r') israw = 1;
        if (o == 'b') more = atoi(optarg);
        if (o == 'q') quiet = atoi(optarg);
        if (o == 'T') dylib = realpath(optarg, 0);
        if (o == 'o') out = optarg;
    }
    getcwd(cwd, sizeof cwd); mkdir("tmp", 0755); realpath(v[0], self);
    atexit(stop); signal(SIGINT, sig); signal(SIGTERM, sig); signal(SIGALRM, sig); signal(SIGPIPE, SIG_IGN); alarm(600);
    if (dylib) {
        int fd = open("tmp/eg.trace", O_RDWR | O_CREAT | O_TRUNC, 0600);
        ftruncate(fd, sizeof *T);
        T = mmap(0, sizeof *T, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    }
    for (int i = optind; i < c && nm < MAXM; i++) {
        struct mux *m = &M[nm]; char *eq = strchr(v[i], '='); if (!eq) die("NAME=BINARY");
        snprintf(m->name, sizeof m->name, "%.*s", (int)(eq - v[i]), v[i]);
        if (!realpath(eq + 1, m->bin)) die(eq + 1);
        m->tmux = !strncmp(m->name, "tmux", 4), m->v = calloc(n, sizeof(double));
        snprintf(m->sock, sizeof m->sock, "%s/.ph-eg-%d-%d.sock", getenv("HOME"), getpid(), nm);
        snprintf(m->dir, sizeof m->dir, "%s/tmp/eg-%d", cwd, nm); mkdir(m->dir, 0700); nm++;
        char st[700], lg[700]; snprintf(st, sizeof st, "%s/layout.json", m->dir); snprintf(lg, sizeof lg, "%s/log", m->dir); unlink(st);
        char *prog[] = {israw ? self : "/bin/cat", israw ? "rawcat" : "-u", 0};
        if (m->tmux) {
            char *a[] = {m->bin, "-S", m->sock, "-f", "/dev/null", "new-session", "-d", "-x", "160", "-y", "50", prog[0], prog[1], ";", "set", "-g", "mouse", "on", 0};
            if (run(m, "d", a, 1)) die("tmux");
        } else {
            char *a[] = {m->bin, "daemon", m->sock, st, lg, 0};
            m->daemon = run(m, "d", a, 0);
            for (int k = 0; k < 500 && access(m->sock, F_OK); k++) ms(5);
            ms(50);
        }
        for (int k = 0; k <= more; k++) {
            if (m->tmux && k == more) break;
            char *a[] = {m->bin, m->tmux ? "-S" : "new", m->tmux ? m->sock : prog[0], m->tmux ? "new-window" : prog[1], m->tmux ? prog[0] : 0, prog[1], 0};
            if (run(m, "x", a, 1)) die("open a pane");
        }
        struct winsize ws = {50, 160, 0, 0};
        m->client = forkpty(&m->pty, 0, 0, &ws);
        if (!m->client) {
            env(m, "c");
            if (m->tmux) execl(m->bin, m->bin, "-S", m->sock, "attach", NULL); else execl(m->bin, m->bin, NULL);
            _exit(127);
        }
        until(m, 0, 700);
    }
    ms(1300); // past the daemon's look at what runs in new panes
    FILE *f = out ? fopen(out, "w") : 0;
    double l0[3]; getloadavg(l0, 3);
    for (int k = 0; k < n; k++) for (int j = 0; j < nm; j++) {
        struct mux *m = &M[(j + k) % nm];
        until(m, 0, quiet);
        if (T) atomic_store(&T->n, 0), atomic_store(&T->on, 1);
        uint64_t a = now();
        write(m->pty, "%", 1);
        if (!until(m, "%", 3000)) die("no echo in 3 s");
        uint64_t b = now();
        m->v[k] = (b - a) / 1000.;
        if (T) {
            ms(3); atomic_store(&T->on, 0);
            uint32_t r = atomic_load(&T->n); if (r > MAXR) r = MAXR;
            if (f) fprintf(f, "K\t%s\t%d\t%.1f\n", m->name, k, m->v[k]);
            for (uint32_t i = 0; f && i < r; i++) { struct rec *e = &T->r[i];
                fprintf(f, "E\t%.1f\t%.1f\t%c\t%u\t%.10s\t%d\t%d\n", (int64_t)(e->t0 - a) / 1000., (int64_t)(e->t1 - a) / 1000., e->role, e->tid, e->call, e->fd, e->ret); }
        }
        write(m->pty, "\x7f", 1);
    }
    double l1[3]; getloadavg(l1, 3);
    printf("%d keys each, %s, %d more tabs, quiet %d ms, load %.1f to %.1f\n", n, israw ? "raw program" : "cat", more, quiet, l0[0], l1[0]);
    printf("%-16s %7s %7s %7s %7s %7s   us\n", "", "p10", "p25", "p50", "p75", "p95");
    for (int i = 0; i < nm; i++) {
        double *x = M[i].v; qsort(x, n, sizeof *x, cmp);
        printf("%-16s %7.0f %7.0f %7.0f %7.0f %7.0f\n", M[i].name, at(x, n, .1), at(x, n, .25), at(x, n, .5), at(x, n, .75), at(x, n, .95));
    }
    return 0;
}
