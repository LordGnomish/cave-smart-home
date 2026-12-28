#include "hue_wire.h"
#include <string.h>
#define L "11111111-1111-1111-1111-111111111111"
#define D "22222222-2222-2222-2222-222222222222"
#define Z "33333333-3333-3333-3333-333333333333"
#define ENV(s) "{\"errors\":[],\"data\":[{" s "}]}"
#define LIGHT "\"id\":\"" L "\",\"type\":\"light\",\"owner\":{\"rid\":\"" D "\",\"rtype\":\"device\"}"
#define DEVICE "\"id\":\"" D "\",\"type\":\"device\",\"services\":[{\"rid\":\"" L "\",\"rtype\":\"light\"},{\"rid\":\"" Z "\",\"rtype\":\"zigbee_connectivity\"}]"
#define ZIG "\"id\":\"" Z "\",\"type\":\"zigbee_connectivity\",\"owner\":{\"rid\":\"" D "\",\"rtype\":\"device\"}"
/* Pure fixture-only ABI. Never reads a device, file, credentials, or environment. */
uint8_t cave_hue_wire_fixture(uint8_t which,uint16_t (*out)[6]){
 if(!out)return 0;
 memset(*out,0,sizeof *out);
 const char*l=NULL,*d=ENV(DEVICE),*z=ENV(ZIG ",\"status\":\"connected\"");
 switch(which){
 case 0:l=ENV(LIGHT ",\"on\":{\"on\":false},\"dimming\":{\"brightness\":73.31}");break;
 case 1:l=ENV(LIGHT ",\"on\":{\"on\":true},\"dimming\":{\"brightness\":0}");break;
 case 2:l=ENV(LIGHT ",\"on\":{\"on\":true}");break;
 case 3:l=ENV(LIGHT ",\"dimming\":{\"brightness\":100}");break;
 case 4:l=ENV(LIGHT ",\"on\":{\"on\":false},\"dimming\":{}");break;
 case 5:l=ENV(LIGHT ",\"on\":{\"on\":true,\"on\":false}");break;
 case 6:l=ENV(LIGHT ",\"on\":{\"on\":true}");z=ENV(ZIG ",\"status\":\"disconnected\"");break;
 case 7:l=ENV(LIGHT ",\"dimming\":{\"brightness\":100.1}");break;
 default:return 0;
 }
 CaveHueWireDoc docs[3]={{l,strlen(l)},{d,strlen(d)},{z,strlen(z)}};CaveHueWireStatus s;
 if(!cave_hue_wire_parse(docs,L,D,Z,&s))return 0;
 (*out)[0]=s.connected;(*out)[1]=s.on_present;(*out)[2]=s.on;(*out)[3]=s.dimmable;(*out)[4]=s.brightness_present;(*out)[5]=s.brightness_basis_points;
 return 1;
}
