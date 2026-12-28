#define _POSIX_C_SOURCE 200809L
#include "hue_runtime_read.h"
#include <fcntl.h>
#include <stdio.h>
#include <unistd.h>
int main(int argc,char **argv){
 if(argc!=2)return 2;
 int fd=open(argv[1],O_RDONLY|O_DIRECTORY|O_CLOEXEC|O_NOFOLLOW);if(fd<0)return 2;
 uint64_t raw=cave_hue_runtime_fixture_packed((uint32_t)fd);close(fd);
 printf("%llu\n",(unsigned long long)raw);return 0;
}
