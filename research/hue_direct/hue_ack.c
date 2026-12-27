/* Acceptance only: ACK does not prove resulting lamp state. */
#include <jansson.h>
#include <stdint.h>
#include <stddef.h>
#include <string.h>
uint8_t cave_hue_ack(const uint8_t *buf,size_t len,const char *id){
 if(!buf||!len||len>32768||!id||strlen(id)!=36)return 0;
 json_t *root=json_loadb((const char *)buf,len,JSON_REJECT_DUPLICATES,NULL);
 uint8_t ok=0;
 if(!json_is_object(root)||json_object_size(root)!=2)goto end;
 json_t *errors=json_object_get(root,"errors"),*data=json_object_get(root,"data");
 if(!json_is_array(errors)||json_array_size(errors)||!json_is_array(data)||json_array_size(data)!=1)goto end;
 json_t *item=json_array_get(data,0);
 if(!json_is_object(item)||json_object_size(item)!=2)goto end;
 json_t *rid=json_object_get(item,"rid"),*rtype=json_object_get(item,"rtype");
 if(!json_is_string(rid)||json_string_length(rid)!=36||memcmp(json_string_value(rid),id,36)||
 !json_is_string(rtype)||json_string_length(rtype)!=5||memcmp(json_string_value(rtype),"light",5))goto end;
 ok=1;
 end:json_decref(root);return ok;
}
