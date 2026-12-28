#define _POSIX_C_SOURCE 200809L
#include "hue_binding.h"
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <jansson.h>
#include <stddef.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
#define MAX_BINDING 4096u
static int same(const struct stat*a,const struct stat*b){
 return a->st_dev==b->st_dev&&a->st_ino==b->st_ino&&a->st_mode==b->st_mode&&a->st_uid==b->st_uid&&a->st_gid==b->st_gid&&a->st_nlink==b->st_nlink&&a->st_size==b->st_size&&a->st_mtim.tv_sec==b->st_mtim.tv_sec&&a->st_mtim.tv_nsec==b->st_mtim.tv_nsec&&a->st_ctim.tv_sec==b->st_ctim.tv_sec&&a->st_ctim.tv_nsec==b->st_ctim.tv_nsec;
}
static int dir_ok(const struct stat *s){return S_ISDIR(s->st_mode)&&s->st_uid==geteuid()&&(s->st_mode&07777)==0700;}
static int file_ok(const struct stat*s){return S_ISREG(s->st_mode)&&s->st_uid==geteuid()&&s->st_nlink==1&&((s->st_mode&07777)==0400||(s->st_mode&07777)==0600)&&s->st_size>0&&s->st_size<=MAX_BINDING;}
static const char *str(json_t *v,size_t min,size_t max){
 if(!json_is_string(v))return NULL;
 size_t n=json_string_length(v);const char*s=json_string_value(v);
 if(n<min||n>max||memchr(s,0,n))return NULL;
 return s;
}
static int host_ok(const char*s){
 if(!s)return 0;
 size_t n=strlen(s),label=0;int alpha=0;
 for(size_t i=0;i<n;i++){unsigned char k=s[i];if(k=='.'){if(!label||s[i-1]=='-')return 0;label=0;continue;}if(k>='a'&&k<='z')alpha=1;else if(!(k>='0'&&k<='9')&&k!='-')return 0;if((!label&&k=='-')||++label>63)return 0;}
 return alpha&&label&&s[n-1]!='-';
}
static int uuid_ok(const char*s){
 if(!s||strlen(s)!=36)return 0;
 int nonzero=0;for(size_t i=0;i<36;i++){unsigned char k=s[i];if(i==8||i==13||i==18||i==23){if(k!='-')return 0;}else{if(!((k>='0'&&k<='9')||(k>='a'&&k<='f')))return 0;if(k!='0')nonzero=1;}}
 return nonzero;
}
static int ip_ok(const char*s,uint8_t prefix,uint8_t out[4]){
 char canonical[INET_ADDRSTRLEN];uint8_t ip[4];
 if(!s||prefix>30||inet_pton(AF_INET,s,ip)!=1||!inet_ntop(AF_INET,ip,canonical,sizeof canonical)||strcmp(canonical,s))return 0;
 unsigned p=ip[0]==10?8:(ip[0]==172&&ip[1]>=16&&ip[1]<=31?12:(ip[0]==192&&ip[1]==168?16:0));
 if(!p||prefix<p)return 0;
 uint32_t a=((uint32_t)ip[0]<<24)|((uint32_t)ip[1]<<16)|((uint32_t)ip[2]<<8)|ip[3],mask=UINT32_MAX>>prefix;
 if((a&mask)==0||(a&mask)==mask)return 0;
 memcpy(out,ip,4);return 1;
}
#ifdef CAVE_HUE_BINDING_TEST
static void (*hook)(int);
void cave_hue_binding_test_hook(void (*fn)(int)){hook=fn;}
#endif
int cave_hue_binding_load_at(int dirfd,CaveHueBinding*out){
 if(!out)return 0;
 memset(out,0,sizeof *out);
 if(dirfd<0)return 0;
 struct stat dir,dir_after,before,after,path;int fd=-1,ok=0;
 char buf[MAX_BINDING],chunk[256];size_t used=0;json_t*root=NULL;CaveHueBinding tmp={0};
 if(fstat(dirfd,&dir)||!dir_ok(&dir))goto done;
 fd=openat(dirfd,"binding.json",O_RDONLY|O_CLOEXEC|O_NOFOLLOW|O_NONBLOCK);
 if(fd<0||fstat(fd,&before)||!file_ok(&before))goto done;
#ifdef CAVE_HUE_BINDING_TEST
 if(hook)hook(dirfd);
#endif
 for(;;){ssize_t n=read(fd,chunk,sizeof chunk);if(n<0){if(errno==EINTR)continue;goto done;}if(!n)break;if((size_t)n>sizeof buf-used)goto done;memcpy(buf+used,chunk,(size_t)n);used+=(size_t)n;}
 if(used!=(size_t)before.st_size||memchr(buf,0,used)||fstat(fd,&after)||!same(&before,&after)||fstatat(dirfd,"binding.json",&path,AT_SYMLINK_NOFOLLOW)||!same(&after,&path)||fstat(dirfd,&dir_after)||!dir_ok(&dir_after)||!same(&dir,&dir_after))goto done;
 root=json_loadb(buf,used,JSON_REJECT_DUPLICATES,NULL);
 if(!json_is_object(root)||json_object_size(root)!=6)goto done;
 json_t*pr=json_object_get(root,"prefix");
 if(!json_is_integer(pr)||json_integer_value(pr)<8||json_integer_value(pr)>30)goto done;
 tmp.prefix=(uint8_t)json_integer_value(pr);
 const char*i=str(json_object_get(root,"ip"),7,15),*h=str(json_object_get(root,"hostname"),1,253),*l=str(json_object_get(root,"light_id"),36,36),*d=str(json_object_get(root,"device_id"),36,36),*z=str(json_object_get(root,"zigbee_id"),36,36);
 if(!ip_ok(i,tmp.prefix,tmp.ip)||!host_ok(h)||!uuid_ok(l)||!uuid_ok(d)||!uuid_ok(z)||!strcmp(l,d)||!strcmp(l,z)||!strcmp(d,z))goto done;
 memcpy(tmp.hostname,h,strlen(h));memcpy(tmp.light_id,l,36);memcpy(tmp.device_id,d,36);memcpy(tmp.zigbee_id,z,36);ok=1;
 done:if(fd>=0&&close(fd))ok=0;json_decref(root);if(ok)*out=tmp;return ok;
}
