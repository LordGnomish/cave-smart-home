#define _POSIX_C_SOURCE 200809L
#include "hue_runtime_read.h"
#include "hue_acquire.h"
#include "hue_app_key.h"
#include "hue_binding.h"
#include <openssl/pem.h>
#include <openssl/x509v3.h>
#include <openssl/crypto.h>
#include <fcntl.h>
#include <limits.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
typedef int (*Acquire)(const CaveHueReadBinding*,CaveHueAcquisition*);
static int mode(const struct stat*s){return s->st_uid==geteuid()&&((s->st_mode&07777)==0400||(s->st_mode&07777)==0600);}
static int hexbyte(uint8_t h){if(h>='0'&&h<='9')return h-'0';if(h>='a'&&h<='f')return h-'a'+10;return -1;}
static int ca_matches(int fd,const CaveHueAppKey *pin){
 uint8_t expected[32]={0},actual[EVP_MAX_MD_SIZE]={0};unsigned int len=0;int ok=0;
 BIO*bio=NULL,*canonical=NULL;X509*cert=NULL;EVP_PKEY*pub=NULL;
 if(pin->len!=64)goto done;
 for(unsigned i=0;i<32;i++){int a=hexbyte(pin->bytes[i*2]),b=hexbyte(pin->bytes[i*2+1]);if(a<0||b<0)goto done;expected[i]=(uint8_t)(a*16+b);}
 bio=BIO_new_fd(fd,BIO_NOCLOSE);if(!bio)goto done;
 cert=PEM_read_bio_X509(bio,NULL,NULL,NULL);if(!cert)goto done;
 /* Reject trailing PEM blocks or data: this trust file is exactly one pinned CA. */
 unsigned char buf[256];int n;
 while((n=BIO_read(bio,buf,sizeof buf))>0){for(int i=0;i<n;++i)if(buf[i]!=' '&&buf[i]!='\r'&&buf[i]!='\n'&&buf[i]!='\t')goto done;}
 if(n<0||X509_check_ca(cert)<=0||X509_check_issued(cert,cert)!=X509_V_OK)goto done;
 pub=X509_get_pubkey(cert);
 if(!pub||X509_verify(cert,pub)!=1||X509_digest(cert,EVP_sha256(),actual,&len)!=1||len!=32||CRYPTO_memcmp(expected,actual,32))goto done;
 /* Canonical encoding avoids additional/leading trust material accepted by a different parser. */
 canonical=BIO_new(BIO_s_mem());if(!canonical||PEM_write_bio_X509(canonical,cert)!=1)goto done;
 char *pem=NULL;long pemlen=BIO_get_mem_data(canonical,&pem);struct stat st;
 if(pemlen<=0||!pem||fstat(fd,&st)||st.st_size!=pemlen)goto done;
 uint8_t bytes[256];long off=0;
 while(off<pemlen){size_t want=(size_t)(pemlen-off);if(want>sizeof bytes)want=sizeof bytes;ssize_t got=pread(fd,bytes,want,off);if(got!=(ssize_t)want||memcmp(bytes,pem+off,want))goto done;off+=got;}
 if(lseek(fd,0,SEEK_SET)<0)goto done;
 ok=1;
 done:EVP_PKEY_free(pub);X509_free(cert);BIO_free(bio);BIO_free(canonical);return ok;
}
static uint64_t runtime(uint32_t rawfd,Acquire acquire){
 if(rawfd>INT_MAX||!acquire)return 0;
 int dirfd=(int)rawfd,ca=-1,empty=-1;uint64_t result=0;
 CaveHueAppKey pin={0};CaveHueBinding cfg={0};CaveHueAcquisition a={0};
 struct stat st,dir;char capath[64],empty_path[64];
 if(fstat(dirfd,&dir)||!S_ISDIR(dir.st_mode)||dir.st_uid!=geteuid()||(dir.st_mode&07777)!=0700)goto done;
 if(!cave_hue_binding_load_at(dirfd,&cfg)||!cave_hue_app_key_load_at(dirfd,"ca.sha256",&pin))goto done;
 ca=openat(dirfd,"ca.pem",O_RDONLY|O_CLOEXEC|O_NOFOLLOW|O_NONBLOCK);
 if(ca<0||fstat(ca,&st)||!S_ISREG(st.st_mode)||!mode(&st)||st.st_nlink!=1||st.st_size<=0||st.st_size>65536||!ca_matches(ca,&pin))goto done;
 empty=openat(dirfd,"empty-ca",O_RDONLY|O_DIRECTORY|O_CLOEXEC|O_NOFOLLOW);
 if(empty<0||fstat(empty,&st)||!S_ISDIR(st.st_mode)||st.st_uid!=geteuid()||(st.st_mode&07777)!=0700)goto done;
 int n=snprintf(capath,sizeof capath,"/proc/self/fd/%d",ca),m=snprintf(empty_path,sizeof empty_path,"/proc/self/fd/%d",empty);
 if(n<0||m<0||(size_t)n>=sizeof capath||(size_t)m>=sizeof empty_path)goto done;
 CaveHueReadBinding b={{0},cfg.prefix,cfg.hostname,cfg.light_id,cfg.device_id,cfg.zigbee_id,capath,empty_path,dirfd};
 memcpy(b.ip,cfg.ip,sizeof b.ip);
 if(!acquire(&b,&a)||a.completed_ms<a.started_ms||a.completed_ms-a.started_ms>=5000)goto done;
 CaveHueWireStatus s=a.status;
 uint8_t flags[]={s.connected,s.on_present,s.on,s.dimmable,s.brightness_present};uint64_t bits=1;
 for(unsigned i=0;i<sizeof flags;i++){if(flags[i]>1)goto done;bits|=((uint64_t)flags[i])<<(i+1);}
 if(s.brightness_basis_points>10000||!s.connected||(!s.on_present&&s.on)||(!s.brightness_present&&s.brightness_basis_points)||(!s.dimmable&&s.brightness_present))goto done;
 result=bits|((uint64_t)s.brightness_basis_points<<8);
 done:cave_hue_app_key_clear(&pin);if(ca>=0)close(ca);if(empty>=0)close(empty);return result;
}
uint64_t cave_hue_runtime_read_packed(uint32_t dirfd){return runtime(dirfd,cave_hue_acquire_at);}
#ifdef CAVE_HUE_FIXTURE_TEST
uint64_t cave_hue_runtime_fixture_packed(uint32_t dirfd){return runtime(dirfd,cave_hue_acquire_fixture);}
#endif
