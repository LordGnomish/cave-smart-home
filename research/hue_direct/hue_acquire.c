#define _POSIX_C_SOURCE 200809L
#include "hue_acquire.h"
#include "hue_app_key.h"
#include <string.h>
#include <time.h>
typedef uint8_t (*Read)(const uint8_t[4],uint8_t,const char*,const char*,uint8_t,const char*,const char*,const uint8_t*,size_t,uint8_t(*)[32768],uint64_t*,uint64_t);
uint8_t cave_hue_direct_init(void);
uint8_t cave_hue_http_read_until(const uint8_t[4],uint8_t,const char*,const char*,uint8_t,const char*,const char*,const uint8_t*,size_t,uint8_t(*)[32768],uint64_t*,uint64_t);
static uint64_t tick(void){struct timespec t;if(clock_gettime(CLOCK_MONOTONIC,&t)!=0)return UINT64_MAX;return (uint64_t)t.tv_sec*1000u+(uint64_t)t.tv_nsec/1000000u;}
static void clear(void*p,size_t n){volatile uint8_t *b=p;while(n--)*b++=0;}
static int acquire(const CaveHueReadBinding*b,CaveHueAcquisition*out,Read read){
 if(!out)return 0;
 memset(out,0,sizeof *out);if(!b||!read||!cave_hue_direct_init())return 0;
 CaveHueAppKey key={0};uint8_t raw[3][CAVE_HUE_WIRE_CAP]={0};uint64_t lengths[3]={0};
 CaveHueWireDoc docs[3]={0};CaveHueWireStatus status={0};int ok=0;
 uint64_t start=tick(),end=0;if(start>UINT64_MAX-5000)goto done;
 uint64_t deadline=start+5000;
 if(!cave_hue_app_key_load_at(b->key_dir_fd,"app.key",&key)||tick()>=deadline)goto done;
 const char *ids[3]={b->light_id,b->device_id,b->zigbee_id};
 for(unsigned i=0;i<3;i++){
  uint64_t now=tick();if(now<start||now>=deadline||!read(b->ip,b->prefix,b->hostname,ids[i],(uint8_t)(i+1),b->ca_file,b->empty_ca_dir,key.bytes,key.len,&raw[i],&lengths[i],deadline)||lengths[i]==0||lengths[i]>CAVE_HUE_WIRE_CAP)goto done;
  docs[i].body=(const char*)raw[i];docs[i].len=(size_t)lengths[i];
 }
 if(!cave_hue_wire_parse(docs,ids[0],ids[1],ids[2],&status))goto done;
 end=tick();if(end<start||end>=deadline)goto done;
 out->started_ms=start;out->completed_ms=end;out->status=status;ok=1;
 done:cave_hue_app_key_clear(&key);clear(raw,sizeof raw);clear(&status,sizeof status);
 if(!ok)memset(out,0,sizeof *out);
 return ok;
}
int cave_hue_acquire_at(const CaveHueReadBinding*b,CaveHueAcquisition*out){return acquire(b,out,cave_hue_http_read_until);}
#ifdef CAVE_HUE_FIXTURE_TEST
uint8_t cave_hue_http_fixture_until(const uint8_t[4],uint8_t,const char*,const char*,uint8_t,const char*,const char*,const uint8_t*,size_t,uint8_t(*)[32768],uint64_t*,uint64_t);
int cave_hue_acquire_fixture(const CaveHueReadBinding*b,CaveHueAcquisition*out){return acquire(b,out,cave_hue_http_fixture_until);}
#endif
