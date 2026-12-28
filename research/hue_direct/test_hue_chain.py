"""Real synthetic HTTPS GET -> production raw parser, no physical device."""
import json,os,pathlib,socket,ssl,subprocess,sys,tempfile,threading,time,hashlib
BIN=str(pathlib.Path(sys.argv[1]).resolve())
NATIVE=len(sys.argv)==3 and sys.argv[2]=='--native-runtime'
RUNTIME=len(sys.argv)==3 and sys.argv[2] in ('--runtime','--native-runtime')
HOST='bridge.fixture.test'
ids=['11111111-1111-1111-1111-111111111111','22222222-2222-2222-2222-222222222222','33333333-3333-3333-3333-333333333333']
kinds=['light','device','zigbee_connectivity']
paths=[f'GET /clip/v2/resource/{kind}/{uid} HTTP/1.1'.encode() for kind,uid in zip(kinds,ids, strict=True)]
def openssl(*args):subprocess.run(['openssl',*map(str,args)],check=True,capture_output=True,timeout=20)
def setup(d):
    openssl('req','-x509','-newkey','rsa:2048','-nodes','-days','1','-subj','/CN=Synthetic Chain CA','-addext','basicConstraints=critical,CA:TRUE','-keyout',d/'ca.key','-out',d/'ca.pem')
    openssl('req','-newkey','rsa:2048','-nodes','-subj',f'/CN={HOST}','-keyout',d/'server.key','-out',d/'server.csr')
    (d/'ext').write_text(f'subjectAltName=DNS:{HOST}\nkeyUsage=digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\n')
    openssl('x509','-req','-in',d/'server.csr','-CA',d/'ca.pem','-CAkey',d/'ca.key','-CAcreateserial','-days','1','-extfile',d/'ext','-out',d/'server.pem')
    (d/'empty-ca').mkdir()
    ctx=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER);ctx.minimum_version=ssl.TLSVersion.TLSv1_2
    ctx.load_cert_chain(d/'server.pem',d/'server.key')
    return ctx
def envelope(v):return json.dumps({'errors':[],'data':[v]},separators=(',',':')).encode()
def docs(on):
    return [
      envelope({'id':ids[0],'type':'light','owner':{'rid':ids[1],'rtype':'device'},'on':{'on':on},'dimming':{'brightness':73.31}}),
      envelope({'id':ids[1],'type':'device','services':[{'rid':ids[0],'rtype':'light'},{'rid':ids[2],'rtype':'zigbee_connectivity'}]}),
      envelope({'id':ids[2],'type':'zigbee_connectivity','owner':{'rid':ids[1],'rtype':'device'},'status':'connected'})]
def run(d,ctx,name,bodies,expected,expected_requests=3,host=HOST,bad_http=None,delay=0):
    listener=socket.socket();listener.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
    listener.bind(('127.0.0.1',18443));listener.listen(4);listener.settimeout(.15)
    done=threading.Event();requests=[];errors=[]
    def server():
        try:
            while not done.is_set():
                try:raw,_=listener.accept()
                except socket.timeout:continue
                with raw:
                    raw.settimeout(2)
                    try:
                        with ctx.wrap_socket(raw,server_side=True) as conn:
                            req=b''
                            while b'\r\n\r\n' not in req and len(req)<8192:
                                x=conn.recv(1024)
                                if not x:break
                                req+=x
                            if not req:continue
                            idx=len(requests);requests.append(req)
                            if idx>=3:continue
                            if req.split(b'\r\n')[0]!=paths[idx] or b'\r\nhue-application-key: synthetic-key\r\n' not in req.lower():
                                errors.append('wrong path or key');continue
                            body=bodies[idx];status=b'403 Forbidden' if idx==bad_http else b'200 OK'
                            if delay:time.sleep(delay)
                            conn.sendall(b'HTTP/1.1 '+status+b'\r\nContent-Type: application/json\r\nContent-Length: '+str(len(body)).encode()+b'\r\nConnection: close\r\n\r\n'+body)
                    except (OSError,ssl.SSLError):
                        if expected_requests!=0 and not delay:errors.append('unexpected TLS failure')
        finally:listener.close()
    thread=threading.Thread(target=server);thread.start()
    log=d/'synthetic-keylog.txt'
    if RUNTIME:
        binding=d/'binding.json'
        binding.write_text(json.dumps({'ip':'10.2.3.4','prefix':24,'hostname':host,'light_id':ids[0],'device_id':ids[1],'zigbee_id':ids[2]},separators=(',',':')))
        binding.chmod(0o600)
    started=time.monotonic()
    launcher='import os,sys; fd=os.open(sys.argv[2], os.O_RDONLY|os.O_DIRECTORY|os.O_NOFOLLOW); os.dup2(fd,3,inheritable=True) if fd!=3 else os.set_inheritable(3,True); os.execv(sys.argv[1],[sys.argv[1]])'
    args=[sys.executable,'-c',launcher,BIN,str(d)] if NATIVE else ([BIN,str(d)] if RUNTIME else [BIN,host,str(d/'ca.pem'),str(d/'empty-ca'),str(d)])
    try:p=subprocess.run(args,capture_output=True,timeout=8,env=dict(os.environ,SSLKEYLOGFILE=str(log),HTTPS_PROXY='http://127.0.0.1:1'))
    finally:elapsed=time.monotonic()-started;done.set();thread.join(4)
    if thread.is_alive() or errors or len(requests)!=expected_requests:raise SystemExit(f'{name}: server observations failed: {errors}, {len(requests)}')
    if log.exists() and any(x.strip() and not x.startswith('#') for x in log.read_text().splitlines()):raise SystemExit('TLS logging')
    if p.returncode!=0 or p.stderr:raise SystemExit(f'{name}: {p.returncode} {p.stdout!r} {p.stderr!r}')
    if NATIVE:
        known=expected['valid'] and expected['connected'] and expected['on_present']
        bright=bool(known and expected['dimmable'] and expected['brightness_present'])
        expected_native={'reported_power_class':(2 if expected['on'] else 1) if known else 0,'brightness_usable':bright,'mode':'read_only'}
        if bright:expected_native['brightness_bp']=expected['brightness_bp']
        actual=json.loads(p.stdout);expected=expected_native
    elif RUNTIME:
        packed=int(p.stdout)
        if packed<0 or packed>>22 or packed&0xc0:raise SystemExit(f'{name}: invalid packed result')
        actual=dict(valid=bool(packed&1),connected=(packed>>1)&1,on_present=(packed>>2)&1,on=(packed>>3)&1,dimmable=(packed>>4)&1,brightness_present=(packed>>5)&1,brightness_bp=packed>>8)
    else:actual=json.loads(p.stdout)
    if actual!=expected:raise SystemExit(f'{name}: {actual!r} != {expected!r}')
    if delay and elapsed>=5.8:raise SystemExit(f'{name}: exceeded total client bound: {elapsed}')
    print('PASS',name)
def want(on):return dict(valid=True,connected=1,on_present=1,on=int(on),dimmable=1,brightness_present=1,brightness_bp=7331)
zero=dict(valid=False,connected=0,on_present=0,on=0,dimmable=0,brightness_present=0,brightness_bp=0)
with tempfile.TemporaryDirectory() as tmp:
    d=pathlib.Path(tmp);ctx=setup(d)
    if RUNTIME:
        ca=d/'ca.pem';ca.chmod(0o600);(d/'empty-ca').chmod(0o700)
        pin=d/'ca.sha256';digest=hashlib.sha256(subprocess.check_output(['openssl','x509','-in',str(ca),'-outform','DER'])).hexdigest()
        pin.write_text(digest);pin.chmod(0o600)
    key=d/'app.key';key.write_bytes(b'synthetic-key');key.chmod(0o600)
    run(d,ctx,'TLS and parser on',docs(True),want(True))
    run(d,ctx,'TLS and parser off',docs(False),want(False))
    miss=docs(True);miss[1]=miss[1].replace(ids[1].encode(),ids[0].encode())
    run(d,ctx,'wrong device identity clears output',miss,zero)
    malformed=docs(True);malformed[2]=b'{'
    run(d,ctx,'malformed third resource clears output',malformed,zero)
    run(d,ctx,'wrong certificate hostname before header',docs(True),zero,expected_requests=0,host='wrong.fixture.test')
    run(d,ctx,'second GET denied stops before third',docs(True),zero,expected_requests=2,bad_http=1)
    run(d,ctx,'aggregate deadline denies final response',docs(True),zero,delay=1.8)
    key.chmod(0o640)
    run(d,ctx,'insecure key mode denies before HTTP',docs(True),zero,expected_requests=0)
    key.chmod(0o600);key.unlink()
    run(d,ctx,'missing key denies before HTTP',docs(True),zero,expected_requests=0)
    key.write_bytes(b'bad\nkey');key.chmod(0o600)
    run(d,ctx,'invalid key bytes deny before HTTP',docs(True),zero,expected_requests=0)
    if RUNTIME:
        key.write_bytes(b'synthetic-key')
        pin.write_text('0'*64)
        run(d,ctx,'CA fingerprint mismatch before HTTP',docs(True),zero,expected_requests=0)
        pin.write_text(digest)
        ca.chmod(0o644)
        run(d,ctx,'unprotected CA file before HTTP',docs(True),zero,expected_requests=0)
        ca.chmod(0o600)
        canonical=ca.read_bytes();ca.write_bytes(canonical+canonical)
        run(d,ctx,'extra trusted CA block before HTTP',docs(True),zero,expected_requests=0)
        ca.write_bytes(canonical)
        run(d,ctx,'restored canonical pinned CA',docs(True),want(True))
print('14/14 native pinned-binding runtime read chains passed' if NATIVE else ('14/14 pinned-binding runtime read chains passed' if RUNTIME else '10/10 synthetic protected-key HTTPS to wire acquisition chains passed'))
