#define CAVE_HUE_FIXTURE_TEST 1
#include "hue_direct.c"
int main(int argc,char **argv){
 if(argc!=6||!cave_hue_direct_init())return 2;
 uint8_t out[32768];uint64_t len=99;memset(out,0xa5,sizeof out);
 const uint8_t normal[]="synthetic-key";
 const uint8_t bad[]="invalid\r\n";
 uint8_t rc=cave_hue_http_fixture(argv[1],argv[2],1,argv[3],argv[4],strcmp(argv[5],"badkey")==0?bad:normal,strcmp(argv[5],"badkey")==0?sizeof bad-1:sizeof normal-1,&out,&len);
 if(rc==1){if(len!=11||memcmp(out,"{\"ok\":true}",11))return 3;puts("VERIFIED_FIXTURE");return 0;}
 if(len!=0)return 3;
 for(size_t i=0;i<sizeof out;++i)if(out[i]!=0)return 3;
 puts("DENIED_ZERO_OUTPUT");return 0;
}
