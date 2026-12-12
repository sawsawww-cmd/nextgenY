/* SPDX-License-Identifier: MIT */
#include <errno.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/prctl.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <unistd.h>

static void stop_group(int ignored) {
    (void)ignored;
    kill(-getpgrp(), SIGKILL);
}

int main(int argc, char **argv) {
    if (argc < 2 || argv[1][0] != '/') {
        return 125;
    }

    pid_t caller = getppid();
    if (setsid() == -1) {
        perror("setsid");
        return 125;
    }
    struct sigaction action = {0};
    action.sa_handler = stop_group;
    sigemptyset(&action.sa_mask);
    if (sigaction(SIGTERM, &action, NULL) || sigaction(SIGINT, &action, NULL)
        || prctl(PR_SET_PDEATHSIG, SIGTERM) == -1) {
        perror("supervisor");
        return 125;
    }
    if (getppid() != caller) {
        stop_group(SIGTERM);
    }

    pid_t parent = getpid();
    pid_t child = fork();
    if (child < 0) {
        perror("fork");
        return 125;
    }
    if (child == 0) {
        signal(SIGTERM, SIG_DFL);
        signal(SIGINT, SIG_DFL);
        if (prctl(PR_SET_PDEATHSIG, SIGKILL) == -1 || getppid() != parent) {
            _exit(125);
        }
        execv(argv[1], argv + 1);
        perror("exec");
        _exit(126);
    }

    int status;
    while (waitpid(child, &status, 0) < 0) {
        if (errno != EINTR) {
            perror("waitpid");
            return 125;
        }
    }
    if (WIFEXITED(status)) {
        return WEXITSTATUS(status);
    }
    return 128 + WTERMSIG(status);
}
