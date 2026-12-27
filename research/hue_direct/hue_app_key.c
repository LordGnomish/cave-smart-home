#define _POSIX_C_SOURCE 200809L
#include "hue_app_key.h"
#include <errno.h>
#include <fcntl.h>
#include <stdbool.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
static void zero(void *p,size_t n){volatile uint8_t *b=p;while(n--)*b++=0;}
void cave_hue_app_key_clear(CaveHueAppKey *out){if(out)zero(out,sizeof *out);}
static bool same(const struct stat*a,const struct stat*b){
 return a->st_dev==b->st_dev&&a->st_ino==b->st_ino&&a->st_mode==b->st_mode&&a->st_uid==b->st_uid&&
 a->st_gid==b->st_gid&&a->st_nlink==b->st_nlink&&a->st_size==b->st_size&&
 a->st_mtim.tv_sec==b->st_mtim.tv_sec&&a->st_mtim.tv_nsec==b->st_mtim.tv_nsec&&
 a->st_ctim.tv_sec==b->st_ctim.tv_sec&&a->st_ctim.tv_nsec==b->st_ctim.tv_nsec;
}
#ifdef CAVE_HUE_KEY_TEST
static void (*test_hook)(int,const char *);
void cave_hue_key_test_hook(void (*fn)(int,const char *)){test_hook=fn;}
#endif
int cave_hue_app_key_load_at(int dirfd,const char*basename,CaveHueAppKey*out){
 if(!out)return 0;
 cave_hue_app_key_clear(out);
 uint8_t tmp[CAVE_HUE_KEY_MAX+1]={0};
 struct stat d,before,after,path;int fd=-1,ok=0;size_t used=0,expected=0;
 if(dirfd<0||!basename||!*basename||strnlen(basename,129)>128||strchr(basename,'/')||!strcmp(basename,".")||!strcmp(basename,".."))goto end;
 if(fstat(dirfd,&d)||!S_ISDIR(d.st_mode)||d.st_uid!=geteuid()||(d.st_mode&07777)!=0700)goto end;
 fd=openat(dirfd,basename,O_RDONLY|O_NOFOLLOW|O_CLOEXEC|O_NONBLOCK);
 if(fd<0||fstat(fd,&before)||!S_ISREG(before.st_mode)||before.st_uid!=geteuid()||before.st_nlink!=1||
    ((before.st_mode&07777)!=0400&&(before.st_mode&07777)!=0600)||before.st_size<=0||before.st_size>(off_t)CAVE_HUE_KEY_MAX)goto end;
 expected=(size_t)before.st_size;
#ifdef CAVE_HUE_KEY_TEST
 if(test_hook)test_hook(dirfd,basename);
#endif
 /* Fixed single-byte bounded read, no size arithmetic from file metadata. */
 while(used<sizeof tmp){
   uint8_t byte=0;
   ssize_t n=read(fd,&byte,1);
   if(n<0){if(errno==EINTR)continue;goto end;}
   if(n==0)break;
   if(n!=1)goto end;
   tmp[used++]=byte;
   if(used>expected)goto end;
 }
 if(used!=expected)goto end;
 for(size_t i=0;i<used;i++)if(tmp[i]<0x21||tmp[i]>0x7e)goto end;
 if(fstat(fd,&after)||!same(&before,&after)||fstatat(dirfd,basename,&path,AT_SYMLINK_NOFOLLOW)||!same(&after,&path))goto end;
 if(fstat(dirfd,&path)||!S_ISDIR(path.st_mode)||path.st_uid!=geteuid()||(path.st_mode&07777)!=0700||path.st_ino!=d.st_ino||path.st_dev!=d.st_dev)goto end;
 memcpy(out->bytes,tmp,used);out->len=used;ok=1;
 end: if(fd>=0&&close(fd))ok=0;
 zero(tmp,sizeof tmp);
 if(!ok)cave_hue_app_key_clear(out);
 return ok;
}
