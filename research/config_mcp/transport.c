
/* Research-only bounded MCP stdio transport using Jansson, no handwritten JSON.
 * Native Rattle owns config integrity and semantic decisions; C only parses,
 * frames and serializes. No file paths, network or device access. */
#include <jansson.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    uint8_t wire[1064], digest[32];
    uint64_t len, previous, registry, scenario;
} CaveMcpRequest;
static json_t *pending_id=NULL;
static int legacy_initialized=0, legacy_negotiated=0;

static int output(json_t *id,json_t *value,int error) {
    json_t *envelope=json_object();
    if(!envelope||!value){json_decref(envelope);json_decref(value);return 0;}
    int ok=json_object_set_new(envelope,"jsonrpc",json_string("2.0"))==0 &&
           json_object_set(envelope,"id",id?id:json_null())==0 &&
           json_object_set(envelope,error?"error":"result",value)==0;
    json_decref(value);
    char *text=ok?json_dumps(envelope,JSON_COMPACT|JSON_ENCODE_ANY):NULL;
    json_decref(envelope);
    if(!text)return 0;
    ok=fputs(text,stdout)>=0 && fputc('\n',stdout)!=EOF && fflush(stdout)==0;
    free(text);return ok;
}
static int rpc_error(json_t *id,int code,const char *msg){
    return output(id,json_pack("{s:i,s:s}","code",code,"message",msg),1);
}
static int tool_error(json_t *id){
    return output(id,json_pack("{s:b,s:[{s:s,s:s}]}","isError",1,"content","type","text","text","invalid synthetic config arguments or tool"),0);
}
static int exact_string(json_t *v,const char *wanted){
    return json_is_string(v)&&json_string_length(v)==strlen(wanted)&&memcmp(json_string_value(v),wanted,strlen(wanted))==0;
}
static int valid_id(json_t *id){
    return json_is_integer(id)||(json_is_string(id)&&json_string_length(id)>0&&json_string_length(id)<=128);
}
static const char *tools_json="{\"tools\":[{\"name\":\"config_wire_check\",\"description\":\"Check synthetic config bytes and supplied digest; no authority or activation\",\"inputSchema\":{\"type\":\"object\",\"properties\":{\"wire_hex\":{\"type\":\"string\",\"maxLength\":2128,\"pattern\":\"^[0-9a-f]*$\"},\"sha256\":{\"type\":\"string\",\"minLength\":64,\"maxLength\":64,\"pattern\":\"^[0-9a-f]{64}$\"},\"previous\":{\"type\":\"string\",\"maxLength\":20,\"pattern\":\"^(0|[1-9][0-9]*)$\"},\"registry\":{\"type\":\"string\",\"maxLength\":20,\"pattern\":\"^(0|[1-9][0-9]*)$\"}},\"required\":[\"wire_hex\",\"sha256\",\"previous\",\"registry\"],\"additionalProperties\":false},\"annotations\":{\"readOnlyHint\":true,\"destructiveHint\":false,\"idempotentHint\":true,\"openWorldHint\":false}},{\"name\":\"shadow_fixture_check\",\"description\":\"Execute a closed native synthetic shadow fixture; no real reads or device control\",\"inputSchema\":{\"type\":\"object\",\"properties\":{\"scenario\":{\"type\":\"string\",\"enum\":[\"hue_on\",\"hue_revoked\",\"ventilation_boost\",\"ventilation_stale_safety\",\"ventilation_stove_hold\",\"real_read\"]}},\"required\":[\"scenario\"],\"additionalProperties\":false},\"annotations\":{\"readOnlyHint\":true,\"destructiveHint\":false,\"idempotentHint\":true,\"openWorldHint\":false}}]}";
static int modern(json_t *params){
    json_t *m=json_object_get(params,"_meta");
    return json_is_object(m)&&exact_string(json_object_get(m,"io.modelcontextprotocol/protocolVersion"),"2026-07-28")&&json_is_object(json_object_get(m,"io.modelcontextprotocol/clientCapabilities"));
}
static int nibble(unsigned char c){if(c>='0'&&c<='9')return c-'0';if(c>='a'&&c<='f')return c-'a'+10;return -1;}
static int decode_hex(json_t *v,uint8_t *out,size_t cap,size_t *n){
    if(!json_is_string(v))return 0;
    size_t len=json_string_length(v);const char *s=json_string_value(v);
    if(len>cap*2||len%2)return 0;
    for(size_t i=0;i<len/2;++i){int a=nibble((unsigned char)s[2*i]),b=nibble((unsigned char)s[2*i+1]);if(a<0||b<0)return 0;out[i]=(uint8_t)((a<<4)|b);}
    *n=len/2;return 1;
}
static int decode_u64(json_t *v,uint64_t *out){
    if(!json_is_string(v))return 0;
    size_t n=json_string_length(v);const char*s=json_string_value(v);uint64_t x=0;
    if(!n||n>20||(n>1&&s[0]=='0'))return 0;
    for(size_t i=0;i<n;++i){if(s[i]<'0'||s[i]>'9')return 0;unsigned d=(unsigned)(s[i]-'0');if(x>(UINT64_MAX-d)/10)return 0;x=x*10+d;}
    *out=x;return 1;
}
static int decode_args(json_t *params,CaveMcpRequest *r){
    json_t *args=json_object_get(params,"arguments");size_t n=0,h=0;
    if(!json_is_object(args)||json_object_size(args)!=4)return 0;
    memset(r,0,sizeof *r);
    if(!decode_hex(json_object_get(args,"wire_hex"),r->wire,sizeof r->wire,&n)||
       !decode_hex(json_object_get(args,"sha256"),r->digest,sizeof r->digest,&h)||h!=32||
       !decode_u64(json_object_get(args,"previous"),&r->previous)||!decode_u64(json_object_get(args,"registry"),&r->registry))return 0;
    r->len=n;return 1;
}
static int decode_shadow(json_t *params,CaveMcpRequest *r){
    json_t *args=json_object_get(params,"arguments");
    if(!json_is_object(args)||json_object_size(args)!=1)return 0;
    json_t *name=json_object_get(args,"scenario");
    static const char *names[]={"hue_on","hue_revoked","ventilation_boost","ventilation_stale_safety","ventilation_stove_hold","real_read"};
    for(size_t i=0;i<6;++i)if(exact_string(name,names[i])){memset(r,0,sizeof *r);r->scenario=(uint64_t)i+1;return 1;}
    return 0;
}
/* returns 0 EOF, 1 valid config request, 2 handled protocol message, 4 valid shadow request,
 * 3 unrecoverable input/output. Never retains the borrowed output pointer. */
uint8_t cave_mcp_next(CaveMcpRequest *req) {
    if(!req||pending_id)return 3;
    char line[4096];size_t n=0;int ch;
    while((ch=fgetc(stdin))!=EOF && ch!='\n') {
        if(n==sizeof line)return 3; /* close overlong session without allocating */
        line[n++]=(char)ch;
    }
    if(ch==EOF&&ferror(stdin))return 3;
    if(!n&&ch==EOF)return 0;
    if(!n)return 2;
    json_error_t err;json_t *root=json_loadb(line,n,JSON_REJECT_DUPLICATES,&err);
    if(!root)return rpc_error(NULL,-32700,"Invalid JSON")?2:3;
    json_t *id=json_object_get(root,"id"),*method=json_object_get(root,"method"),*params=json_object_get(root,"params");
    uint8_t result=2;
    if(!json_is_object(root)||!exact_string(json_object_get(root,"jsonrpc"),"2.0")||!json_is_string(method)||(id&&!valid_id(id))) {
        result=rpc_error(NULL,-32600,"Invalid request")?2:3;goto finish;
    }
    if(!id) {
        if(exact_string(method,"notifications/initialized")&&legacy_negotiated)legacy_initialized=1;
        goto finish; /* notifications never receive replies */
    }
    if(exact_string(method,"initialize")) {
        if(legacy_negotiated||!json_is_object(params)||!json_is_object(json_object_get(params,"clientInfo"))||!json_is_object(json_object_get(params,"capabilities"))||!json_is_string(json_object_get(params,"protocolVersion"))) {
            result=rpc_error(id,-32602,"Invalid initialize")?2:3;goto finish;
        }
        legacy_negotiated=1;
        result=output(id,json_loads("{\"protocolVersion\":\"2025-11-25\",\"capabilities\":{\"tools\":{\"listChanged\":false}},\"serverInfo\":{\"name\":\"cave-config-research\",\"version\":\"0.1.0\"}}",0,NULL),0)?2:3;
        goto finish;
    }
    if(exact_string(method,"ping")){result=output(id,json_object(),0)?2:3;goto finish;}
    if(!legacy_initialized&&!modern(params)){result=rpc_error(id,-32600,"Initialize or modern protocol metadata required")?2:3;goto finish;}
    if(exact_string(method,"tools/list")) {
        result=output(id,json_loads(tools_json,JSON_REJECT_DUPLICATES,NULL),0)?2:3;goto finish;
    }
    if(exact_string(method,"tools/call")) {
        if(json_is_object(params)&&exact_string(json_object_get(params,"name"),"shadow_fixture_check")) {
            if(!decode_shadow(params,req)){result=tool_error(id)?2:3;goto finish;}
            pending_id=json_incref(id);result=4;goto finish;
        }
        if(!json_is_object(params)||!exact_string(json_object_get(params,"name"),"config_wire_check")||!decode_args(params,req)){
            result=tool_error(id)?2:3;goto finish;
        }
        pending_id=json_incref(id);result=1;goto finish;
    }
    result=rpc_error(id,-32601,"Method not found")?2:3;
finish:
    json_decref(root);return result;
}
uint8_t cave_mcp_reply(uint8_t code,uint64_t generation,uint32_t count){
    if(!pending_id)return 0;
    /* Full uint64 cannot fit Jansson's signed JSON integer; encode this
     * known numeric-only result with a bounded snprintf, no untrusted strings.
     * Jansson still encloses and escapes it as MCP text content. */
    char body[256];int n=snprintf(body,sizeof body,"{\"code\":%u,\"generation\":%llu,\"count\":%u,\"trusted\":false,\"mode\":\"synthetic_config_digest_only\"}",(unsigned)code,(unsigned long long)generation,(unsigned)count);
    json_t *id=pending_id;pending_id=NULL;
    int ok=n>0&&(size_t)n<sizeof body&&output(id,json_pack("{s:[{s:s,s:s}]}","content","type","text","text",body),0);
    json_decref(id);return (uint8_t)ok;
}

uint8_t cave_mcp_shadow_reply(uint64_t scenario,uint8_t status,uint8_t domain_status,uint8_t op,uint64_t expires){
    if(!pending_id||scenario<1||scenario>6)return 0;
    static const char *names[]={"hue_on","hue_revoked","ventilation_boost","ventilation_stale_safety","ventilation_stove_hold","real_read"};
    if(scenario==6&&(status!=34||domain_status!=0||op!=0||expires!=0))return 0;
    char body[512];
    int n=snprintf(body,sizeof body,"{\"scenario\":\"%s\",\"status\":%u,\"domain_status\":%u,\"op\":%u,\"expires\":%llu,\"source\":\"%s\",\"trusted\":false,\"control_enabled\":false,\"real_read_enabled\":false,\"clock\":\"fixture_logical\"}",names[scenario-1],(unsigned)status,(unsigned)domain_status,(unsigned)op,(unsigned long long)expires,scenario==6?"none":"synthetic_fixture");
    json_t *id=pending_id;pending_id=NULL;
    int ok=n>0&&(size_t)n<sizeof body&&output(id,json_pack("{s:[{s:s,s:s}]}","content","type","text","text",body),0);
    json_decref(id);return (uint8_t)ok;
}
