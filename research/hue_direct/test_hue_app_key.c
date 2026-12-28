#define _POSIX_C_SOURCE 200809L
#include "hue_app_key.h"
#include <assert.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
static void put(int dir,const char*n,const void*b,size_t len,mode_t mode){
 int fd=openat(dir,n,O_WRONLY|O_CREAT|O_TRUNC|O_CLOEXEC,0600);assert(fd>=0);
 assert(write(fd,b,len)==(ssize_t)len);assert(fchmod(fd,mode)==0);assert(close(fd)==0);
}
static void denied(int d,const char*n){CaveHueAppKey key;memset(&key,0xa5,sizeof key);assert(!cave_hue_app_key_load_at(d,n,&key));uint8_t*z=(uint8_t*)&key;for(size_t i=0;i<sizeof key;i++)assert(z[i]==0);}
static void swap(int d,const char*n){assert(renameat(d,n,d,"old")==0);put(d,n,"different",9,0600);}
static void append(int d,const char*n){int fd=openat(d,n,O_WRONLY|O_APPEND);assert(fd>=0&&write(fd,"x",1)==1&&close(fd)==0);}
int main(void){
 char dir[]="/tmp/cave-key-fixture.XXXXXX";assert(mkdtemp(dir));int d=open(dir,O_RDONLY|O_DIRECTORY|O_CLOEXEC);assert(d>=0);
 put(d,"valid","synthetic-key",13,0600);CaveHueAppKey k={0};assert(cave_hue_app_key_load_at(d,"valid",&k)&&k.len==13&&!memcmp(k.bytes,"synthetic-key",13));cave_hue_app_key_clear(&k);for(size_t i=0;i<sizeof k;i++)assert(((uint8_t*)&k)[i]==0);
 put(d,"readonly","synthetic-key",13,0400);assert(cave_hue_app_key_load_at(d,"readonly",&k));cave_hue_app_key_clear(&k);
 put(d,"perms","synthetic-key",13,0640);denied(d,"perms");
 put(d,"empty","",0,0600);denied(d,"empty");
 uint8_t over[129];memset(over,'x',sizeof over);put(d,"over",over,sizeof over,0600);denied(d,"over");
 put(d,"crlf","bad\r\n",5,0600);denied(d,"crlf");
 put(d,"space","bad key",7,0600);denied(d,"space");
 uint8_t hi[2]={0xc3,0xa7};put(d,"high",hi,2,0600);denied(d,"high");
 assert(symlinkat("valid",d,"link")==0);denied(d,"link");
 assert(mkfifoat(d,"fifo",0600)==0);denied(d,"fifo");
 assert(linkat(d,"valid",d,"alias",0)==0);denied(d,"alias");assert(unlinkat(d,"alias",0)==0);
 denied(d,"../valid");denied(d,".");denied(d,"missing");
 put(d,"swap","same-size",9,0600);cave_hue_key_test_hook(swap);denied(d,"swap");cave_hue_key_test_hook(NULL);
 put(d,"append","abcdef",6,0600);cave_hue_key_test_hook(append);denied(d,"append");cave_hue_key_test_hook(NULL);
 assert(fchmod(d,0750)==0);denied(d,"valid");assert(fchmod(d,0700)==0);
 const char* names[]={"valid","readonly","perms","empty","over","crlf","space","high","link","fifo","swap","old","append"};
 for(size_t i=0;i<sizeof names/sizeof names[0];i++)assert(unlinkat(d,names[i],0)==0);
 assert(close(d)==0&&rmdir(dir)==0);puts("17 synthetic app-key load cases and explicit cleanup passed; no actual credentials");return 0;
}
