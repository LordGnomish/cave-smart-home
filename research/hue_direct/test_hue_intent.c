#include "hue_intent.h"
#include <stdio.h>
#include <string.h>
#include <assert.h>
#define RID "11111111-1111-4111-8111-111111111111"
#define LID "22222222-2222-4222-8222-222222222222"
#define FIELD(r,a,l,v) "{\"request_id\":\"" r "\",\"action\":\"" a "\",\"resource_id\":\"" l "\",\"desired_on\":" v "}"
static unsigned tests=0;
static void check(const char *b,size_t n,const char *allowed,int pass,int on){
 CaveHueClientIntent out;memset(&out,0xa5,sizeof out);
 assert(cave_hue_intent_parse(b,n,allowed,&out)==pass);tests++;
 if(pass){assert(!strcmp(out.request_id,RID)&&!strcmp(out.resource_id,LID)&&out.desired_on==on);}
 else for(size_t i=0;i<sizeof out;i++)assert(((uint8_t*)&out)[i]==0);
}
int main(void){
 const char good[]=FIELD(RID,"turn_on",LID,"true");
 const char *bad[]={
 FIELD(RID,"turn_on",LID,"false"),FIELD(RID,"turn_off",LID,"true"),
 FIELD(RID,"toggle",LID,"true"),FIELD(RID,"turn_on",LID,"1"),FIELD(RID,"turn_on",LID,"\"true\""),FIELD(RID,"turn_on",LID,"null"),
 FIELD("00000000-0000-0000-0000-000000000000","turn_on",LID,"true"),FIELD("A1111111-1111-4111-8111-111111111111","turn_on",LID,"true"),
 FIELD("x","turn_on",LID,"true"),FIELD(RID,"turn_on",RID,"true"),FIELD(RID,"turn_on",LID "\\u0000","true"),
 FIELD(RID,"turn_on\\u0000",LID,"true"),FIELD(RID "\\u0000","turn_on",LID,"true"),
 "{}","[]","null","{\"request_id\":\"" RID "\",\"action\":\"turn_on\",\"resource_id\":\"" LID "\"}",
 "{\"request_id\":\"" RID "\",\"action\":\"turn_on\",\"resource_id\":\"" LID "\",\"other\":true}",
 "{\"request_id\":\"" RID "\",\"action\":\"turn_on\",\"resource_id\":\"" LID "\",\"desired_on\":true,\"other\":true}",
 "{\"request_id\":\"" RID "\",\"action\":\"turn_on\",\"resource_id\":\"" LID "\",\"desired_on\":true,\"desired_on\":false}",
 FIELD(RID,"turn_on",LID,"true") "x", FIELD(RID,"turn_on",LID,"true") "{}", "\xef\xbb\xbf" FIELD(RID,"turn_on",LID,"true")
 };
 check(good,strlen(good),LID,1,1);
 const char off[]=FIELD(RID,"turn_off",LID,"false");check(off,strlen(off),LID,1,0);
 for(size_t i=0;i<sizeof bad/sizeof bad[0];i++)check(bad[i],strlen(bad[i]),LID,0,0);
 check(good,strlen(good),RID,0,0);check(good,strlen(good),NULL,0,0);check(good,strlen(good),"bad",0,0);
 check(NULL,1,LID,0,0);check(good,0,LID,0,0);check(good,sizeof good,LID,0,0);
 char large[1025];memset(large,' ',sizeof large);check(large,sizeof large,LID,0,0);
 assert(tests==32);printf("%u/%u synthetic client intent cases passed; no authorization or dispatch\n",tests,tests);
}
