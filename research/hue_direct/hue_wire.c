#include "hue_wire.h"
#include <jansson.h>
#include <math.h>
#include <string.h>
static int hex_lower(char c){return (c>='0'&&c<='9')||(c>='a'&&c<='f');}
static int uuid(const char*s){
 if(!s)return 0;
 for(size_t i=0;i<36;i++){char x=s[i];if(i==8||i==13||i==18||i==23){if(x!='-')return 0;}else if(!hex_lower(x))return 0;}
 return s[36]=='\0';
}
static int eq(const json_t*v,const char*s){return s&&json_is_string(v)&&json_string_length(v)==strlen(s)&&memcmp(json_string_value(v),s,strlen(s))==0;}
static int json_uuid(const json_t*v){return json_is_string(v)&&json_string_length(v)==36&&uuid(json_string_value(v));}
static int ref(const json_t*v,const char*rid,const char*rtype){
 return json_is_object(v)&&eq(json_object_get(v,"rid"),rid)&&eq(json_object_get(v,"rtype"),rtype);
}
static const json_t *resource(const json_t*root,const char*id,const char*type){
 if(!json_is_object(root)||json_object_size(root)!=2)return NULL;
 const json_t*e=json_object_get(root,"errors"),*a=json_object_get(root,"data");
 if(!json_is_array(e)||json_array_size(e)!=0||!json_is_array(a)||json_array_size(a)!=1)return NULL;
 const json_t*r=json_array_get(a,0);
 if(!json_is_object(r)||!eq(json_object_get(r,"id"),id)||!eq(json_object_get(r,"type"),type))return NULL;
 return r;
}
static int services(const json_t*d,const char*light,const char*zigbee){
 const json_t*a=json_object_get(d,"services");if(!json_is_array(a))return 0;
 size_t n=json_array_size(a);if(n<2||n>128)return 0;
 int l=0,z=0;
 for(size_t i=0;i<n;i++){
   const json_t*v=json_array_get(a,i),*id=json_object_get(v,"rid"),*t=json_object_get(v,"rtype");
   if(!json_is_object(v)||!json_uuid(id)||!json_is_string(t)||json_string_length(t)==0||json_string_length(t)>64)return 0;
   for(size_t j=0;j<i;j++){const json_t*prev=json_object_get(json_array_get(a,j),"rid");if(json_equal(prev,id))return 0;}
   if(eq(id,light)){if(!eq(t,"light"))return 0;l=1;}
   if(eq(id,zigbee)){if(!eq(t,"zigbee_connectivity"))return 0;z=1;}
 }
 return l&&z;
}
int cave_hue_wire_parse(const CaveHueWireDoc docs[3],const char *light_id,const char *device_id,const char *zigbee_id,CaveHueWireStatus*out){
 if(!out)return 0;
 memset(out,0,sizeof *out);
 if(!docs||!uuid(light_id)||!uuid(device_id)||!uuid(zigbee_id)||!strcmp(light_id,device_id)||!strcmp(light_id,zigbee_id)||!strcmp(device_id,zigbee_id))return 0;
 json_t*roots[3]={NULL,NULL,NULL};
 const json_t*rs[3]={NULL,NULL,NULL};
 const char*ids[3]={light_id,device_id,zigbee_id};const char*types[3]={"light","device","zigbee_connectivity"};
 CaveHueWireStatus val={0};int ok=0;
 for(size_t i=0;i<3;i++){
   if(!docs[i].body||docs[i].len==0||docs[i].len>CAVE_HUE_WIRE_CAP)goto end;
   json_error_t err;roots[i]=json_loadb(docs[i].body,docs[i].len,JSON_REJECT_DUPLICATES,&err);
   if(!roots[i])goto end;
   rs[i]=resource(roots[i],ids[i],types[i]);if(!rs[i])goto end;
 }
 if(!ref(json_object_get(rs[0],"owner"),device_id,"device")||!ref(json_object_get(rs[2],"owner"),device_id,"device")||
    !services(rs[1],light_id,zigbee_id)||!eq(json_object_get(rs[2],"status"),"connected"))goto end;
 val.connected=1;
 const json_t*on=json_object_get(rs[0],"on");
 if(on){if(!json_is_object(on)||!json_is_boolean(json_object_get(on,"on")))goto end;val.on_present=1;val.on=(uint8_t)json_is_true(json_object_get(on,"on"));}
 const json_t*dim=json_object_get(rs[0],"dimming");
 if(dim){
   if(!json_is_object(dim))goto end;
   val.dimmable=1;const json_t*b=json_object_get(dim,"brightness");
   if(b){
     if(!json_is_number(b))goto end;
     double n=json_number_value(b);if(!isfinite(n)||n<0||n>100)goto end;
     double bp=floor(n*100.0+0.5);if(bp<0||bp>10000)goto end;
     val.brightness_present=1;val.brightness_basis_points=(uint16_t)bp;
   }
 }
 *out=val;ok=1;
end:
 for(size_t i=0;i<3;i++)if(roots[i])json_decref(roots[i]);
 return ok;
}
