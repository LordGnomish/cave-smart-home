#include "hue_intent.h"
#include <jansson.h>
#include <string.h>
static int uuid(const char *s,size_t n){
 if(!s||n!=36)return 0;
 int nonzero=0;
 for(size_t i=0;i<36;i++){unsigned char k=s[i];if(i==8||i==13||i==18||i==23){if(k!='-')return 0;}else{if(!((k>='0'&&k<='9')||(k>='a'&&k<='f')))return 0;if(k!='0')nonzero=1;}}
 return nonzero;
}
static int equal(json_t *v,const char *s,size_t n){return json_is_string(v)&&json_string_length(v)==n&&!memcmp(json_string_value(v),s,n);}
int cave_hue_intent_parse(const char *body,size_t length,const char *allowed_id,CaveHueClientIntent *out){
 if(!out)return 0;
 memset(out,0,sizeof *out);
 if(!body||length==0||length>1024||!allowed_id||!uuid(allowed_id,strlen(allowed_id))||memchr(body,0,length))return 0;
 json_t *root=json_loadb(body,length,JSON_REJECT_DUPLICATES,NULL);
 int ok=0;
 if(!json_is_object(root)||json_object_size(root)!=4)goto end;
 json_t *req=json_object_get(root,"request_id"),*act=json_object_get(root,"action"),*res=json_object_get(root,"resource_id"),*on=json_object_get(root,"desired_on");
 if(!json_is_string(req)||!uuid(json_string_value(req),json_string_length(req))||!equal(res,allowed_id,36)||!json_is_boolean(on))goto end;
 if(json_is_true(on)?!equal(act,"turn_on",7):!equal(act,"turn_off",8))goto end;
 memcpy(out->request_id,json_string_value(req),36);memcpy(out->resource_id,allowed_id,36);out->desired_on=(uint8_t)json_is_true(on);ok=1;
 end:json_decref(root);return ok;
}
