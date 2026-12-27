#define _POSIX_C_SOURCE 200809L
#include "hue_binding.h"
#include <assert.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
#define L "11111111-1111-4111-8111-111111111111"
#define D "22222222-2222-4222-8222-222222222222"
#define Z "33333333-3333-4333-8333-333333333333"
#define B(ip,p,h,l,d,z) "{\"ip\":\"" ip "\",\"prefix\":" p ",\"hostname\":\"" h "\",\"light_id\":\"" l "\",\"device_id\":\"" d "\",\"zigbee_id\":\"" z "\"}"
#define GOOD B("10.2.3.4","24","bridge.fixture.test",L,D,Z)
static unsigned n=0;
static void put(int d,const char*body,size_t len,mode_t mode){int f=openat(d,"binding.json",O_WRONLY|O_CREAT|O_TRUNC|O_CLOEXEC,0600);assert(f>=0);assert(write(f,body,len)==(ssize_t)len);assert(fchmod(f,mode)==0);assert(close(f)==0);}
static void check(int d,int pass){CaveHueBinding b;memset(&b,0xa5,sizeof b);assert(cave_hue_binding_load_at(d,&b)==pass);n++;if(pass){assert(b.ip[0]==10&&b.ip[3]==4&&b.prefix==24&&!strcmp(b.hostname,"bridge.fixture.test")&&!strcmp(b.light_id,L)&&!strcmp(b.device_id,D)&&!strcmp(b.zigbee_id,Z));}else for(size_t i=0;i<sizeof b;i++)assert(((uint8_t*)&b)[i]==0);}
static void swap(int d){assert(renameat(d,"binding.json",d,"old")==0);put(d,GOOD,strlen(GOOD),0600);}
int main(void){
 char dir[]="/tmp/cave-binding-XXXXXX";assert(mkdtemp(dir));int d=open(dir,O_RDONLY|O_DIRECTORY|O_CLOEXEC);assert(d>=0);
 put(d,GOOD,strlen(GOOD),0600);check(d,1);
 const char*bad[]={
 B("8.8.8.8","24","bridge.fixture.test",L,D,Z),B("010.2.3.4","24","bridge.fixture.test",L,D,Z),
 B("10.2.3.0","24","bridge.fixture.test",L,D,Z),B("10.2.3.255","24","bridge.fixture.test",L,D,Z),
 B("172.15.3.4","16","bridge.fixture.test",L,D,Z),B("192.168.3.4","8","bridge.fixture.test",L,D,Z),
 B("10.2.3.4","31","bridge.fixture.test",L,D,Z),B("10.2.3.4","\"24\"","bridge.fixture.test",L,D,Z),
 B("10.2.3.4","24","BRIDGE.fixture.test",L,D,Z),B("10.2.3.4","24","1234",L,D,Z),
 B("10.2.3.4","24","bridge..test",L,D,Z),B("10.2.3.4","24","bridge-.test",L,D,Z),
 B("10.2.3.4","24","bridge.fixture.test",L,L,Z),B("10.2.3.4","24","bridge.fixture.test","00000000-0000-0000-0000-000000000000",D,Z),
 B("10.2.3.4","24","bridge.fixture.test\\u0000",L,D,Z),B("10.2.3.4","24","bridge.fixture.test",L "\\u0000",D,Z),
 GOOD "{}", "{}", "[]","{\"ip\":\"10.2.3.4\",\"prefix\":24,\"prefix\":16}", 
 "{\"ip\":\"10.2.3.4\",\"prefix\":24,\"hostname\":\"bridge.fixture.test\",\"light_id\":\"" L "\",\"device_id\":\"" D "\",\"zigbee_id\":\"" Z "\",\"extra\":true}"
 };
 for(size_t i=0;i<sizeof bad/sizeof bad[0];i++){put(d,bad[i],strlen(bad[i]),0600);check(d,0);}
 put(d,GOOD,strlen(GOOD),0640);check(d,0);put(d,GOOD,strlen(GOOD),0600);
 assert(fchmod(d,0750)==0);check(d,0);assert(fchmod(d,0700)==0);
 assert(linkat(d,"binding.json",d,"alias",0)==0);check(d,0);assert(unlinkat(d,"alias",0)==0);
 cave_hue_binding_test_hook(swap);check(d,0);cave_hue_binding_test_hook(NULL);assert(unlinkat(d,"old",0)==0);
 assert(unlinkat(d,"binding.json",0)==0);check(d,0);
 assert(symlinkat("alias",d,"binding.json")==0);check(d,0);assert(unlinkat(d,"binding.json",0)==0);
 assert(mkfifoat(d,"binding.json",0600)==0);check(d,0);assert(unlinkat(d,"binding.json",0)==0);
 char large[4097];memset(large,' ',sizeof large);put(d,large,sizeof large,0600);check(d,0);
 assert(unlinkat(d,"binding.json",0)==0&&close(d)==0&&rmdir(dir)==0);
 assert(n==30);printf("%u/%u protected synthetic binding admission cases passed\n",n,n);
}
