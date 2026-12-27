"""Real synthetic HTTPS GET -> production raw parser, no physical device."""
import json,os,pathlib,socket,ssl,subprocess,sys,tempfile,threading,time
BIN=str(pathlib.Path(sys.argv[1]).resolve())
HOST='bridge.fixture.test'
ids=['11111111-1111-1111-1111-111111111111','22222222-2222-2222-2222-222222222222','33333333-3333-3333-3333-333333333333']
kinds=['light','device','zigbee_connectivity']
paths=[f'GET /clip/v2/resource/{kind}/{uid} HTTP/1.1'.encode() for kind,uid in zip(kinds,ids)]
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
    started=time.monotonic()
    try:p=subprocess.run([BIN,host,str(d/'ca.pem'),str(d/'empty-ca'),str(d)],capture_output=True,timeout=8,env=dict(os.environ,SSLKEYLOGFILE=str(log),HTTPS_PROXY='http://127.0.0.1:1'))
    finally:elapsed=time.monotonic()-started;done.set();thread.join(4)
    if thread.is_alive() or errors or len(requests)!=expected_requests:raise SystemExit(f'{name}: server observations failed: {errors}, {len(requests)}')
    if log.exists() and any(x.strip() and not x.startswith('#') for x in log.read_text().splitlines()):raise SystemExit('TLS logging')
    if p.returncode!=0 or p.stderr or json.loads(p.stdout)!=expected:raise SystemExit(f'{name}: {p.returncode} {p.stdout!r} {p.stderr!r}')
    if delay and elapsed>=5.8:raise SystemExit(f'{name}: exceeded total client bound: {elapsed}')
    print('PASS',name)
def want(on):return dict(valid=True,connected=1,on_present=1,on=int(on),dimmable=1,brightness_present=1,brightness_bp=7331)
zero=dict(valid=False,connected=0,on_present=0,on=0,dimmable=0,brightness_present=0,brightness_bp=0)
with tempfile.TemporaryDirectory() as tmp:
    d=pathlib.Path(tmp);ctx=setup(d)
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
print('10/10 synthetic protected-key HTTPS to wire acquisition chains passed')
