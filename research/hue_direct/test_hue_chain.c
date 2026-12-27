/* Synthetic loopback only. No live endpoint or command. */
#define CAVE_HUE_FIXTURE_TEST 1
#include "hue_direct.c"
#include "hue_wire.h"
#define LIGHT_ID "11111111-1111-1111-1111-111111111111"
#define DEVICE_ID "22222222-2222-2222-2222-222222222222"
#define ZIGBEE_ID "33333333-3333-3333-3333-333333333333"
int main(int argc,char **argv){
 if(argc!=4||!cave_hue_direct_init())return 2;
 const char*ids[3]={LIGHT_ID,DEVICE_ID,ZIGBEE_ID};
 const uint8_t key[]="synthetic-key";
 uint8_t raw[3][CAVE_HUE_WIRE_CAP]={0};
 uint64_t lengths[3]={0};
 CaveHueWireStatus status={0};
 CaveHueWireDoc docs[3]={0};
 uint64_t start=now_ms();int valid=1;
 for(unsigned i=0;i<3;i++){
    if(now_ms()-start>=5000 || !cave_hue_http_fixture(argv[1],ids[i],(uint8_t)(i+1),argv[2],argv[3],key,sizeof(key)-1,&raw[i],&lengths[i])){
        valid=0;break;
    }
    docs[i].body=(const char*)raw[i];docs[i].len=(size_t)lengths[i];
 }
 if(valid && now_ms()-start<5000)valid=cave_hue_wire_parse(docs,ids[0],ids[1],ids[2],&status);
 else valid=0;
 if(!valid)memset(&status,0,sizeof status);
 printf("{\"valid\":%s,\"connected\":%u,\"on_present\":%u,\"on\":%u,\"dimmable\":%u,\"brightness_present\":%u,\"brightness_bp\":%u}\n",
    valid?"true":"false",(unsigned)status.connected,(unsigned)status.on_present,(unsigned)status.on,(unsigned)status.dimmable,(unsigned)status.brightness_present,(unsigned)status.brightness_basis_points);
 wipe(raw,sizeof raw);return 0;
}
