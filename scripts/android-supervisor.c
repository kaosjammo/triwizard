// Static ARM64 Linux supervisor. Adopt Wine's double-forked helpers so the
// sampler can identify the whole tree without matching unrelated process names.
#include <errno.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/prctl.h>
#include <sys/wait.h>
#include <sys/resource.h>
#include <time.h>
#include <unistd.h>

static double now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec + t.tv_nsec * 1e-9;
}
static volatile sig_atomic_t expired;
static void expire(int sig) { (void)sig; expired = 1; }

int main(int argc, char **argv) {
    if (argc < 4 || prctl(PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0)) return 125;
    FILE *receipt = fopen(argv[1], "w");
    if (!receipt) return 125;
    struct sigaction sa = {.sa_handler = expire};
    sigaction(SIGALRM, &sa, NULL);
    alarm(atoi(argv[2]));
    double start = now(), elapsed = 0;
    pid_t child = fork();
    if (child < 0) return 125;
    if (!child) {
        setpgid(0,0);
        execv(argv[3], argv+3);
        perror("exec");
        _exit(127);
    }
    int status, code = 125, attempts = 0;
    for (;;) {
        if (expired) {
            // Only signal this invocation's process group and adopted children.
            if (attempts++ == 5) break;
            if (elapsed == 0) kill(-child, SIGKILL);
            char path[128];
            snprintf(path,sizeof path,"/proc/self/task/%d/children",getpid());
            FILE *children = fopen(path,"r");
            if (children) {
                int pid;
                while (fscanf(children,"%d",&pid)==1) kill(pid,SIGKILL);
                fclose(children);
            }
            alarm(1);
        }
        pid_t pid = waitpid(-1,&status,0);
        if (pid < 0) {
            if (errno == EINTR) continue;
            break;
        }
        if (pid == child) {
            elapsed = now()-start;
            // Mark main exit immediately. The sampler must never substitute a
            // snapshot of detached helpers while the supervisor drains them.
            fprintf(receipt, "%.9f ", elapsed);
            fflush(receipt);
            code = WIFEXITED(status) ? WEXITSTATUS(status) : 128+WTERMSIG(status);
        }
    }
    struct rusage usage;
    if (getrusage(RUSAGE_CHILDREN, &usage)) return 125;
    if (!elapsed) fprintf(receipt, "0 ");
    fprintf(receipt,"%d %ld.%06ld %ld.%06ld\n", expired ? 124 : code,
            usage.ru_utime.tv_sec, usage.ru_utime.tv_usec,
            usage.ru_stime.tv_sec, usage.ru_stime.tv_usec);
    fclose(receipt);
    return 0;
}
