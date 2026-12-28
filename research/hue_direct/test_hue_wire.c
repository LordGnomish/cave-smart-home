#include "hue_wire.h"
#include <stdio.h>
#include <string.h>
#include <stdlib.h>
#define L "11111111-1111-1111-1111-111111111111"
#define D "22222222-2222-2222-2222-222222222222"
#define Z "33333333-3333-3333-3333-333333333333"
#define O "44444444-4444-4444-4444-444444444444"
#define ENV(s) "{\"errors\":[],\"data\":[{" s "}]}"
#define LIGHT "\"id\":\"" L "\",\"type\":\"light\",\"owner\":{\"rid\":\"" D "\",\"rtype\":\"device\"}"
#define DEVICE "\"id\":\"" D "\",\"type\":\"device\",\"services\":[{\"rid\":\"" L "\",\"rtype\":\"light\"},{\"rid\":\"" Z "\",\"rtype\":\"zigbee_connectivity\"}]"
#define ZIG "\"id\":\"" Z "\",\"type\":\"zigbee_connectivity\",\"owner\":{\"rid\":\"" D "\",\"rtype\":\"device\"}"
static const char*valid_l=ENV(LIGHT ",\"on\":{\"on\":false},\"dimming\":{\"brightness\":73.31}");
static const char*valid_d=ENV(DEVICE);
static const char*valid_z=ENV(ZIG ",\"status\":\"connected\"");
static unsigned count=0;
static void check(const char*name,const char*l,const char*d,const char*z,int ok,unsigned onp,unsigned on,unsigned dim,unsigned bp,unsigned val){
 CaveHueWireDoc docs[3]={{l,strlen(l)},{d,strlen(d)},{z,strlen(z)}};CaveHueWireStatus s;memset(&s,0xa5,sizeof s);
 int rc=cave_hue_wire_parse(docs,L,D,Z,&s);
 if(rc!=ok||s.connected!=(unsigned)ok||s.on_present!=onp||s.on!=on||s.dimmable!=dim||s.brightness_present!=bp||s.brightness_basis_points!=val){fprintf(stderr,"FAIL %s\n",name);exit(1);}
 printf("PASS %s\n",name);count++;
}
#define BAD(name,l,d,z) check(name,l,d,z,0,0,0,0,0,0)
int main(void){
 check("off-retained",valid_l,valid_d,valid_z,1,1,0,1,1,7331);
 check("on-zero",ENV(LIGHT ",\"on\":{\"on\":true},\"dimming\":{\"brightness\":0}"),valid_d,valid_z,1,1,1,1,1,0);
 check("absent-dimming",ENV(LIGHT ",\"on\":{\"on\":true}"),valid_d,valid_z,1,1,1,0,0,0);
 check("absent-brightness",ENV(LIGHT ",\"on\":{\"on\":false},\"dimming\":{}"),valid_d,valid_z,1,1,0,1,0,0);
 check("absent-power",ENV(LIGHT ",\"dimming\":{\"brightness\":100}"),valid_d,valid_z,1,0,0,1,1,10000);
 BAD("duplicate-nested",ENV(LIGHT ",\"on\":{\"on\":true,\"on\":false}"),valid_d,valid_z);
 BAD("duplicate-root","{\"errors\":[],\"errors\":[],\"data\":[]}",valid_d,valid_z);
 BAD("extra-root","{\"errors\":[],\"data\":[],\"trusted\":true}",valid_d,valid_z);
 BAD("nonempty-error","{\"errors\":[{}],\"data\":[]}",valid_d,valid_z);
 BAD("missing-resource","{\"errors\":[],\"data\":[]}",valid_d,valid_z);
 BAD("wrong-owner",ENV("\"id\":\"" L "\",\"type\":\"light\",\"owner\":{\"rid\":\"" O "\",\"rtype\":\"device\"}"),valid_d,valid_z);
 BAD("wrong-device-membership",valid_l,ENV("\"id\":\"" D "\",\"type\":\"device\",\"services\":[{\"rid\":\"" O "\",\"rtype\":\"light\"},{\"rid\":\"" Z "\",\"rtype\":\"zigbee_connectivity\"}]"),valid_z);
 BAD("duplicate-service",valid_l,ENV("\"id\":\"" D "\",\"type\":\"device\",\"services\":[{\"rid\":\"" L "\",\"rtype\":\"light\"},{\"rid\":\"" Z "\",\"rtype\":\"zigbee_connectivity\"},{\"rid\":\"" Z "\",\"rtype\":\"zigbee_connectivity\"}]"),valid_z);
 BAD("wrong-type",valid_l,valid_z,valid_z);
 BAD("disconnected",valid_l,valid_d,ENV(ZIG ",\"status\":\"disconnected\""));
 BAD("unknown-status",valid_l,valid_d,ENV(ZIG ",\"status\":\"new-status\""));
 BAD("negative-dimming",ENV(LIGHT ",\"dimming\":{\"brightness\":-0.1}"),valid_d,valid_z);
 BAD("out-of-range",ENV(LIGHT ",\"dimming\":{\"brightness\":100.1}"),valid_d,valid_z);
 BAD("malformed-on",ENV(LIGHT ",\"on\":{\"on\":1}"),valid_d,valid_z);
 BAD("null-brightness",ENV(LIGHT ",\"dimming\":{\"brightness\":null}"),valid_d,valid_z);
 BAD("nan",ENV(LIGHT ",\"dimming\":{\"brightness\":NaN}"),valid_d,valid_z);
 BAD("trailing","{\"errors\":[],\"data\":[]}{} ",valid_d,valid_z);
 BAD("truncated","{\"errors\":[],\"data\":[{",valid_d,valid_z);
 char *large=malloc(CAVE_HUE_WIRE_CAP+2u);if(!large)return 2;memset(large,' ',CAVE_HUE_WIRE_CAP+1u);large[CAVE_HUE_WIRE_CAP+1u]=0;
 BAD("oversize",large,valid_d,valid_z);free(large);
 CaveHueWireDoc docs[3]={{valid_l,strlen(valid_l)},{valid_d,strlen(valid_d)},{valid_z,strlen(valid_z)}};CaveHueWireStatus s;
 if(cave_hue_wire_parse(docs,"short",D,Z,&s)!=0||s.connected!=0)return 1;
 puts("PASS short-provision-id");count++;
 printf("%u synthetic Hue raw cases passed\n",count);return count==25?0:1;
}
