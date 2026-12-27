#define _POSIX_C_SOURCE 200809L
#include "hue_acquire.h"
#include <fcntl.h>
#include <stdio.h>
#include <unistd.h>
#include <string.h>
#define LIGHT_ID "11111111-1111-1111-1111-111111111111"
#define DEVICE_ID "22222222-2222-2222-2222-222222222222"
#define ZIGBEE_ID "33333333-3333-3333-3333-333333333333"
int main(int argc,char **argv){
 if(argc!=5)return 2;
 int fd=open(argv[4],O_RDONLY|O_DIRECTORY|O_CLOEXEC|O_NOFOLLOW);if(fd<0)return 2;
 CaveHueReadBinding b={{0},0,argv[1],LIGHT_ID,DEVICE_ID,ZIGBEE_ID,argv[2],argv[3],fd};
 CaveHueAcquisition result;memset(&result,0xA5,sizeof result);
 int valid=cave_hue_acquire_fixture(&b,&result);close(fd);
 if(valid){if(result.completed_ms<result.started_ms||result.completed_ms-result.started_ms>=5000)return 3;}
 else for(size_t i=0;i<sizeof result;i++)if(((uint8_t*)&result)[i])return 3;
 CaveHueWireStatus status=result.status;
 printf("{\"valid\":%s,\"connected\":%u,\"on_present\":%u,\"on\":%u,\"dimmable\":%u,\"brightness_present\":%u,\"brightness_bp\":%u}\n",
    valid?"true":"false",(unsigned)status.connected,(unsigned)status.on_present,(unsigned)status.on,(unsigned)status.dimmable,(unsigned)status.brightness_present,(unsigned)status.brightness_basis_points);
 return 0;
}
