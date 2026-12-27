#define _POSIX_C_SOURCE 200809L
#include <curl/curl.h>
#include <openssl/ssl.h>
#include <openssl/x509v3.h>
#include <openssl/crypto.h>
#include <arpa/inet.h>
#include <stdint.h>
#include <stddef.h>
#include <stdio.h>
#include <string.h>
#include <strings.h>
#include <time.h>
#include <limits.h>
#include <sys/stat.h>
#include <dirent.h>

/* Owner-provisioned connection inputs only, not a generic HTTP tool.
 * SHA/identity bindings and device-specific profile must be independently verified.
 * This is a legacy device read boundary, separate from strict service-plane PQC. */
static int initialized=0;
/* OpenSSL-only extra leaf admission BEFORE any HTTP request, independently
 * of libcurl's own chain and host verification. libcurl 8.18 opens its context
 * with VERIFY_NONE for later checks; explicitly require default peer verification
 * here, never accept a pre-verification failure. The later curl checks remain on. */
typedef struct { const char *hostname; int armed,leaf_seen,leaf_accepted; } ExactSAN;
static CRYPTO_ONCE hue_ex_once=CRYPTO_ONCE_STATIC_INIT;
static int hue_ex_index=-1;
static void hue_ex_init(void){hue_ex_index=SSL_CTX_get_ex_new_index(0,NULL,NULL,NULL,NULL);}
static int exact_leaf(int preverify,X509_STORE_CTX *store){
 if(!preverify||!store)return 0;
 if(X509_STORE_CTX_get_error_depth(store)!=0)return 1;
 SSL *ssl=X509_STORE_CTX_get_ex_data(store,SSL_get_ex_data_X509_STORE_CTX_idx());
 SSL_CTX *ctx=ssl?SSL_get_SSL_CTX(ssl):NULL;
 ExactSAN *state=ctx?SSL_CTX_get_ex_data(ctx,hue_ex_index):NULL;
 if(!state||!state->armed||state->leaf_seen||!state->hostname)goto reject;
 state->leaf_seen=1;
 X509 *leaf=X509_STORE_CTX_get_current_cert(store);
 if(!leaf||X509_check_host(leaf,state->hostname,0,X509_CHECK_FLAG_NEVER_CHECK_SUBJECT|X509_CHECK_FLAG_NO_WILDCARDS,NULL)!=1)goto reject;
 state->leaf_accepted=1;
 return 1;
 reject:X509_STORE_CTX_set_error(store,X509_V_ERR_APPLICATION_VERIFICATION);return 0;
}
static CURLcode exact_ctx(CURL *easy,void *sslctx,void *data){
 (void)easy; SSL_CTX *ctx=sslctx; ExactSAN *state=data;
 if(!ctx||!state||state->armed||SSL_CTX_get_verify_callback(ctx)!=NULL||
    (SSL_CTX_get_verify_mode(ctx)&~SSL_VERIFY_PEER)!=0)return CURLE_SSL_CONNECT_ERROR;
 if(!CRYPTO_THREAD_run_once(&hue_ex_once,hue_ex_init)||hue_ex_index<0||
    SSL_CTX_get_ex_data(ctx,hue_ex_index)!=NULL||
    SSL_CTX_set_ex_data(ctx,hue_ex_index,state)!=1)return CURLE_SSL_CONNECT_ERROR;
 SSL_CTX_set_verify(ctx,SSL_VERIFY_PEER,exact_leaf);
 SSL_CTX_set_keylog_callback(ctx,NULL);
 SSL_CTX_set_session_cache_mode(ctx,SSL_SESS_CACHE_OFF);
 state->armed=1;return CURLE_OK;
}
static int openssl_backend(void){
 const curl_version_info_data *v=curl_version_info(CURLVERSION_NOW);
 return v&&v->ssl_version&&!strncmp(v->ssl_version,"OpenSSL/",8);
}


typedef struct {
 uint8_t body[32768];
 size_t used,header_bytes;
 unsigned status_lines,ct,cl,te,ce,done;
 size_t length;
 uint64_t deadline;
 /* Exact case-insensitive response-header names, NUL separated. */
 char seen[8192];
 size_t seen_used;
} Sink;

static uint64_t now_ms(void){
 struct timespec t;
 if(clock_gettime(CLOCK_MONOTONIC,&t)!=0)return UINT64_MAX;
 return (uint64_t)t.tv_sec*1000u+(uint64_t)t.tv_nsec/1000000u;
}

static int eq(const char *p,size_t n,const char *s){
 return n==strlen(s)&&strncasecmp(p,s,n)==0;
}

static int header_token(const char *p,size_t n){
 size_t i;
 if(!n)return 0;
 for(i=0;i<n;++i){
  unsigned char c=(unsigned char)p[i];
  if(c<=32||c>=127||strchr("()<>@,;:\\\"/[]?={}",c))return 0;
 }
 return 1;
}

/* Returns zero for a duplicate or exhausted storage; both fail closed. */
static int remember_header(Sink *x,const char *p,size_t n){
 char *s=x->seen,*end=x->seen+x->seen_used;
 if(n+1>sizeof x->seen-x->seen_used)return 0;
 while(s<end){
  size_t l=strlen(s);
  if(l==n&&strncasecmp(s,p,n)==0)return 0;
  s+=l+1;
 }
 memcpy(x->seen+x->seen_used,p,n);
 x->seen[x->seen_used+n]='\0';
 x->seen_used+=n+1;
 return 1;
}

static size_t headers(char *p,size_t s,size_t n,void *v){
 Sink *x=v;
 if(s&&n>SIZE_MAX/s)return 0;
 size_t k=s*n;
 if(k>8192-x->header_bytes||now_ms()>=x->deadline||x->done)return 0;
 x->header_bytes+=k;
 if(k<2||p[k-2]!='\r'||p[k-1]!='\n')return 0;
 k-=2;
 if(!k){x->done=1;return 2;}
 if(k>=5&&!memcmp(p,"HTTP/",5)){
  if(++x->status_lines!=1)return 0;
  return k+2;
 }
 const char *colon=memchr(p,':',k);
 if(!colon||colon==p)return 0;
 size_t name=(size_t)(colon-p);
 const char *a=colon+1,*z=p+k;
 if(!header_token(p,name)||!remember_header(x,p,name))return 0;
 while(a<z&&(*a==' '||*a=='\t'))++a;
 while(z>a&&(z[-1]==' '||z[-1]=='\t'))--z;
 size_t len=(size_t)(z-a);

 /* Trailers would arrive after done and are never accepted. */
 if(eq(p,name,"Trailer"))return 0;
 if(eq(p,name,"Content-Type")){
  if(++x->ct!=1||(!eq(a,len,"application/json")&&!eq(a,len,"application/json; charset=utf-8")))return 0;
 }else if(eq(p,name,"Content-Length")){
  if(++x->cl!=1||x->te||!len)return 0;
  size_t val=0;
  for(size_t i=0;i<len;++i){
   if(a[i]<'0'||a[i]>'9'||val>32768)return 0;
   val=val*10+(unsigned)(a[i]-'0');
  }
  if(val>32768)return 0;
  x->length=val;
 }else if(eq(p,name,"Transfer-Encoding")){
  if(++x->te!=1||x->cl||!eq(a,len,"chunked"))return 0;
 }else if(eq(p,name,"Content-Encoding")){
  if(++x->ce!=1||!eq(a,len,"identity"))return 0;
 }
 return k+2;
}

static size_t body(char *p,size_t s,size_t n,void *v){
 Sink *x=v;
 if(s&&n>SIZE_MAX/s)return 0;
 size_t k=s*n;
 if(!x->done||now_ms()>=x->deadline||k>sizeof x->body-x->used)return 0;
 memcpy(x->body+x->used,p,k);
 x->used+=k;
 return k;
}


static int rfc1918_allowed(const uint8_t ip[4],uint8_t prefix){
 if(!ip||prefix>30)return 0;
 int private_prefix=ip[0]==10?8:(ip[0]==172&&ip[1]>=16&&ip[1]<=31?12:(ip[0]==192&&ip[1]==168?16:0));
 if(!private_prefix||prefix<private_prefix)return 0;
 uint32_t addr=((uint32_t)ip[0]<<24)|((uint32_t)ip[1]<<16)|((uint32_t)ip[2]<<8)|ip[3];
 uint32_t hostmask=UINT32_MAX>>prefix;
 uint32_t host=addr&hostmask;
 return host!=0&&host!=hostmask;
}


static void wipe(void *ptr,size_t n){volatile unsigned char *p=ptr;while(n--)*p++=0;}
static int hostname_ok(const char *s){
 if(!s)return 0;
 size_t n=strnlen(s,254),label=0;int alpha=0;
 if(n==0||n>=254)return 0;
 for(size_t i=0;i<n;++i){
  unsigned char c=(unsigned char)s[i];
  if(c=='.'){if(!label||s[i-1]=='-')return 0;label=0;continue;}
  if(c>='a'&&c<='z')alpha=1;
  else if(!(c>='0'&&c<='9')&&c!='-')return 0;
  if((!label&&c=='-')||++label>63)return 0;
 }
 return alpha&&label&&s[n-1]!='-';
}
static int uuid_ok(const char *s){
 if(!s||strnlen(s,37)!=36)return 0;
 for(size_t i=0;i<36;++i){unsigned char c=(unsigned char)s[i];if(i==8||i==13||i==18||i==23){if(c!='-')return 0;}else if(!((c>='0'&&c<='9')||(c>='a'&&c<='f')))return 0;}
 return 1;
}
static int ca_ok(const char *file,const char *dir){
 struct stat st; struct dirent *entry; DIR *d;
 if(!file||!dir||file[0]!='/'||dir[0]!='/'||strnlen(file,4096)>=4096||strnlen(dir,4096)>=4096)return 0;
 if(stat(file,&st)||!S_ISREG(st.st_mode))return 0;
 if(!(d=opendir(dir)))return 0;
 int ok=1;
 while((entry=readdir(d))!=NULL){if(strcmp(entry->d_name,".")&&strcmp(entry->d_name,"..")){ok=0;break;}}
 closedir(d);return ok;
}
uint8_t cave_hue_direct_init(void){if(initialized)return 1;if(curl_global_init(CURL_GLOBAL_DEFAULT)!=CURLE_OK)return 0;initialized=1;return 1;}
static uint8_t hue_fixed(
 const uint8_t ip4[4],long port,const char *host,const char *uuid,uint8_t resource,uint8_t operation,uint64_t total_deadline,
 const char *ca_file,const char *ca_dir,const uint8_t *key,size_t key_len,
 uint8_t (*out)[32768],uint64_t *len
){
 if(!out||!len)return 0;
 memset(*out,0,32768);*len=0;
 if(!initialized||!openssl_backend()||!hostname_ok(host)||!uuid_ok(uuid)||!ca_ok(ca_file,ca_dir)||!key||key_len==0||key_len>128)return 0;
 for(size_t i=0;i<key_len;++i)if(key[i]<0x21||key[i]>0x7e)return 0;
 const char *kind=resource==1?"light":resource==2?"device":resource==3?"zigbee_connectivity":NULL;
 /* Narrow operation: 0=read, 1=off, 2=on. Only light accepts a write. */
 if(!kind||operation>2||(operation&&resource!=1))return 0;
#ifndef CAVE_HUE_FIXTURE_TEST
 if(operation)return 0; /* no production write until the durable command gate is integrated */
#endif
 char url[420],resolve[300],header[160]={0};
 int n=port==443?snprintf(url,sizeof url,"https://%s/clip/v2/resource/%s/%s",host,kind,uuid):snprintf(url,sizeof url,"https://%s:%ld/clip/v2/resource/%s/%s",host,port,kind,uuid);
 if(n<0||(size_t)n>=sizeof url)return 0;
 n=snprintf(resolve,sizeof resolve,"%s:%ld:%u.%u.%u.%u",host,port,(unsigned)ip4[0],(unsigned)ip4[1],(unsigned)ip4[2],(unsigned)ip4[3]);
 if(n<0||(size_t)n>=sizeof resolve)return 0;
 /* Secret is provisioned in protected memory by caller, never argv/env/log. */
 const char label[]="hue-application-key: ";
 memcpy(header,label,sizeof(label)-1);memcpy(header+sizeof(label)-1,key,key_len);
 uint64_t start=now_ms();if(start>UINT64_MAX-2000){wipe(header,sizeof header);return 0;}
 Sink x={0};x.deadline=start+2000;if(total_deadline<x.deadline)x.deadline=total_deadline;if(start>=x.deadline){wipe(header,sizeof header);return 0;} ExactSAN verify_state={host,0,0,0};
 CURL *h=curl_easy_init();
 struct curl_slist *hs=NULL,*res=NULL,*next=NULL;
 int ok=0;
 if(!h)goto end;
 hs=curl_slist_append(NULL,header);wipe(header,sizeof header);if(!hs)goto end;
 next=curl_slist_append(hs,"Accept-Encoding: identity");if(!next)goto end;hs=next;
 next=curl_slist_append(hs,"Connection: close");if(!next)goto end;hs=next;
 if(operation){next=curl_slist_append(hs,"Content-Type: application/json");if(!next)goto end;hs=next;}
 res=curl_slist_append(NULL,resolve);if(!res)goto end;
 #define OPT(a,b) do {if(curl_easy_setopt(h,a,b)!=CURLE_OK)goto end;}while(0)
 OPT(CURLOPT_URL,url);
 if(!operation){OPT(CURLOPT_HTTPGET,1L);}else{
  const char *payload=operation==2?"{\"on\":{\"on\":true}}":"{\"on\":{\"on\":false}}";
  OPT(CURLOPT_CUSTOMREQUEST,"PUT");OPT(CURLOPT_POSTFIELDS,payload);OPT(CURLOPT_POSTFIELDSIZE,(long)strlen(payload));
 }
 OPT(CURLOPT_PROTOCOLS_STR,"https");OPT(CURLOPT_SSL_VERIFYPEER,1L);OPT(CURLOPT_SSL_VERIFYHOST,2L);
 OPT(CURLOPT_SSLVERSION,(long)CURL_SSLVERSION_TLSv1_2);
 OPT(CURLOPT_CAINFO,ca_file);OPT(CURLOPT_CAPATH,ca_dir);OPT(CURLOPT_CA_CACHE_TIMEOUT,0L);
 OPT(CURLOPT_SSL_CTX_FUNCTION,exact_ctx);OPT(CURLOPT_SSL_CTX_DATA,&verify_state);OPT(CURLOPT_SSL_SESSIONID_CACHE,0L);
 OPT(CURLOPT_RESOLVE,res);OPT(CURLOPT_PROXY,"");OPT(CURLOPT_NOPROXY,"*");OPT(CURLOPT_NETRC,(long)CURL_NETRC_IGNORED);
 OPT(CURLOPT_FOLLOWLOCATION,0L);OPT(CURLOPT_MAXREDIRS,0L);OPT(CURLOPT_IPRESOLVE,(long)CURL_IPRESOLVE_V4);
 OPT(CURLOPT_HTTP_VERSION,(long)CURL_HTTP_VERSION_1_1);OPT(CURLOPT_NOSIGNAL,1L);OPT(CURLOPT_FRESH_CONNECT,1L);OPT(CURLOPT_FORBID_REUSE,1L);
 OPT(CURLOPT_HTTPHEADER,hs);OPT(CURLOPT_HTTP_CONTENT_DECODING,0L);
 OPT(CURLOPT_HEADERFUNCTION,headers);OPT(CURLOPT_HEADERDATA,&x);OPT(CURLOPT_WRITEFUNCTION,body);OPT(CURLOPT_WRITEDATA,&x);
 uint64_t t=now_ms();if(t>=x.deadline)goto end;
 long left=(long)(x.deadline-t);OPT(CURLOPT_TIMEOUT_MS,left);OPT(CURLOPT_CONNECTTIMEOUT_MS,left<500?left:500L);
 if(curl_easy_perform(h)!=CURLE_OK||!verify_state.armed||!verify_state.leaf_seen||!verify_state.leaf_accepted)goto end;
 long status=0,peerport=0,connections=0,redirects=0,verify=1;char *ip=NULL,*effective=NULL;uint8_t peer[4];
 if(curl_easy_getinfo(h,CURLINFO_RESPONSE_CODE,&status)!=CURLE_OK||curl_easy_getinfo(h,CURLINFO_PRIMARY_IP,&ip)!=CURLE_OK||
 curl_easy_getinfo(h,CURLINFO_PRIMARY_PORT,&peerport)!=CURLE_OK||curl_easy_getinfo(h,CURLINFO_NUM_CONNECTS,&connections)!=CURLE_OK||
 curl_easy_getinfo(h,CURLINFO_REDIRECT_COUNT,&redirects)!=CURLE_OK||curl_easy_getinfo(h,CURLINFO_EFFECTIVE_URL,&effective)!=CURLE_OK||
 curl_easy_getinfo(h,CURLINFO_SSL_VERIFYRESULT,&verify)!=CURLE_OK)goto end;
 if(verify!=0||status!=200||!ip||inet_pton(AF_INET,ip,peer)!=1||memcmp(peer,ip4,4)||peerport!=port||connections!=1||redirects||!effective||strcmp(effective,url))goto end;
 if(x.status_lines!=1||!x.done||x.ct!=1||(!x.cl&&!x.te)||(x.cl&&x.used!=x.length)||!x.used)goto end;
 ok=1;
 end:if(h)curl_easy_cleanup(h);
 if(hs&&hs->data){wipe(hs->data,strlen(hs->data));}
 curl_slist_free_all(hs);curl_slist_free_all(res);wipe(header,sizeof header);
 if(!ok||now_ms()>=x.deadline){wipe(&x,sizeof x);return 0;}
 memcpy(*out,x.body,x.used);*len=x.used;wipe(&x,sizeof x);return 1;
}
#undef OPT
uint8_t cave_hue_http_read(const uint8_t ip4[4],uint8_t prefix,const char *host,const char *uuid,uint8_t resource,const char *ca_file,const char *ca_dir,const uint8_t *key,size_t key_len,uint8_t (*out)[32768],uint64_t *len){
 if(!out||!len)return 0;
 memset(*out,0,32768);*len=0;
 if(!rfc1918_allowed(ip4,prefix))return 0;
 return hue_fixed(ip4,443,host,uuid,resource,0,UINT64_MAX,ca_file,ca_dir,key,key_len,out,len);
}
uint8_t cave_hue_http_read_until(const uint8_t ip4[4],uint8_t prefix,const char *host,const char *uuid,uint8_t resource,const char *ca_file,const char *ca_dir,const uint8_t *key,size_t key_len,uint8_t (*out)[32768],uint64_t *len,uint64_t deadline){
 if(!out||!len)return 0;
 memset(*out,0,32768);*len=0;
 if(!rfc1918_allowed(ip4,prefix))return 0;
 return hue_fixed(ip4,443,host,uuid,resource,0,deadline,ca_file,ca_dir,key,key_len,out,len);
}
#ifdef CAVE_HUE_FIXTURE_TEST
uint8_t cave_hue_http_fixture_until(const uint8_t ip4[4],uint8_t prefix,const char *host,const char *uuid,uint8_t resource,const char *ca_file,const char *ca_dir,const uint8_t *key,size_t key_len,uint8_t (*out)[32768],uint64_t *len,uint64_t deadline){
 (void)ip4;(void)prefix;
 static const uint8_t loop[4]={127,0,0,1};
 return hue_fixed(loop,18443,host,uuid,resource,0,deadline,ca_file,ca_dir,key,key_len,out,len);
}
/* Only this fixture binary may reach loopback, with synthetic CA/key. */
uint8_t cave_hue_http_fixture(const char *host,const char *uuid,uint8_t resource,const char *ca_file,const char *ca_dir,const uint8_t *key,size_t key_len,uint8_t (*out)[32768],uint64_t *len){
 static const uint8_t ip4[4]={127,0,0,1};
 return hue_fixed(ip4,18443,host,uuid,resource,0,UINT64_MAX,ca_file,ca_dir,key,key_len,out,len);
}
uint8_t cave_hue_http_set_light_fixture(const char *host,const char *uuid,uint8_t operation,const char *ca_file,const char *ca_dir,const uint8_t *key,size_t key_len,uint8_t (*out)[32768],uint64_t *len){
 static const uint8_t ip4[4]={127,0,0,1};
 if(!out||!len)return 0;
 memset(*out,0,32768);*len=0;
 if(operation!=1&&operation!=2)return 0;
 return hue_fixed(ip4,18443,host,uuid,1,operation,UINT64_MAX,ca_file,ca_dir,key,key_len,out,len);
}
#endif
