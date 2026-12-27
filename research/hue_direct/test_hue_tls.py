"""Only synthetic local HTTPS wire evidence, not actual Hue API schema."""
import json, os, pathlib, socket, ssl, subprocess, sys, tempfile, threading, time
BIN=str(pathlib.Path(sys.argv[1]).resolve())
HOST="bridge.fixture.test"
UUID="00000000-0000-4000-8000-000000000001"
PATH=f"GET /clip/v2/resource/light/{UUID} HTTP/1.1".encode()
BODY=b'{"ok":true}'

def openssl(*args):
    subprocess.run(["openssl",*args],check=True,capture_output=True,timeout=20)

def fixture_cert(d):
    # Test-only keys in disposable directory, not committed or logged.
    openssl("req","-x509","-newkey","rsa:2048","-nodes","-days","1","-subj","/CN=Cave Fixture CA","-addext","basicConstraints=critical,CA:TRUE","-keyout",str(d/"ca.key"),"-out",str(d/"ca.pem"))
    openssl("req","-x509","-newkey","rsa:2048","-nodes","-days","1","-subj","/CN=Unrelated Fixture CA","-keyout",str(d/"wrong.key"),"-out",str(d/"wrong.pem"))
    openssl("req","-newkey","rsa:2048","-nodes","-subj",f"/CN={HOST}","-keyout",str(d/"server.key"),"-out",str(d/"server.csr"))
    (d/"ext").write_text(f"subjectAltName=DNS:{HOST}\nkeyUsage=digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\n")
    openssl("x509","-req","-in",str(d/"server.csr"),"-CA",str(d/"ca.pem"),"-CAkey",str(d/"ca.key"),"-CAcreateserial","-days","1","-extfile",str(d/"ext"),"-out",str(d/"server.pem"))
    (d/"empty-ca").mkdir()
    context=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.minimum_version=ssl.TLSVersion.TLSv1_2
    context.load_cert_chain(d/"server.pem",d/"server.key")
    return context

def require(cond,case):
    if not cond: raise AssertionError(case)

def response(body=BODY,status=b"200 OK",extras=b"",n=None):
    if n is None:n=len(body)
    return b"HTTP/1.1 "+status+b"\r\nContent-Type: application/json\r\nContent-Length: "+str(n).encode()+b"\r\nConnection: close\r\n"+extras+b"\r\n"+body

def run(d,ctx,name,wire,good=False,host=HOST,ca="ca.pem",expect_request=True):
    listener=socket.socket()
    listener.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
    listener.bind(("127.0.0.1",18443));listener.listen(2);listener.settimeout(4)
    seen=[];errors=[]
    def thread():
        try:
            raw,_=listener.accept()
            with raw:
                raw.settimeout(3)
                try:
                    with ctx.wrap_socket(raw,server_side=True) as conn:
                        req=b""
                        while b"\r\n\r\n" not in req and len(req)<8192:
                            got=conn.recv(1024)
                            if not got:break
                            req+=got
                        if req:
                            seen.append(req)
                            try:conn.sendall(wire)
                            except (OSError,ssl.SSLError):pass
                except OSError:
                    if expect_request:errors.append("unexpected TLS failure")
            listener.settimeout(.1)
            try:
                raw,_=listener.accept();raw.close();seen.append(b"extra connection")
            except socket.timeout:pass
        except Exception as e:errors.append(type(e).__name__)
        finally:listener.close()
    th=threading.Thread(target=thread);th.start()
    p=subprocess.run([BIN,host,UUID,str(d/ca),str(d/"empty-ca"),"normal"],capture_output=True,timeout=5,env=dict(os.environ,https_proxy="http://127.0.0.1:1",HTTPS_PROXY="http://127.0.0.1:1"))
    th.join(5)
    require(not th.is_alive() and not errors,(name,'fixture server',errors,'alive',th.is_alive()))
    require(p.returncode==0 and p.stdout.strip()==(b"VERIFIED_FIXTURE" if good else b"DENIED_ZERO_OUTPUT") and not p.stderr,(name,"client status",p.returncode,p.stdout,p.stderr))
    if expect_request:
        require(len(seen)==1 and seen[0].split(b"\r\n")[0]==PATH,name)
        require(b"\r\nhue-application-key: synthetic-key\r\n" in seen[0].lower(),name)
    else:require(not seen,name)
    print("PASS",name)

with tempfile.TemporaryDirectory() as tmp:
    d=pathlib.Path(tmp);ctx=fixture_cert(d)
    run(d,ctx,"verified TLS + exact path/key",response(),good=True)
    run(d,ctx,"wrong CA",response(),ca="wrong.pem",expect_request=False)
    run(d,ctx,"wrong peer hostname",response(),host="wrong.fixture.test",expect_request=False)
    run(d,ctx,"redirect denied",response(status=b"302 Found",extras=b"Location: https://bridge.fixture.test:18443/forbidden\r\n"))
    run(d,ctx,"non200 denied",response(status=b"403 Forbidden"))
    run(d,ctx,"duplicate header denied",response(extras=b"Content-Length: 11\r\n"))
    run(d,ctx,"oversize denied",response(n=32769))
    run(d,ctx,"truncated response denied",response(n=20))
    run(d,ctx,"wrong MIME denied",response().replace(b"application/json",b"text/plain"))
    for name,args in [("invalid UUID path",[HOST,"../unsafe",str(d/"ca.pem"),str(d/"empty-ca"),"normal"]),("key CRLF",[HOST,UUID,str(d/"ca.pem"),str(d/"empty-ca"),"badkey"])]:
        p=subprocess.run([BIN,*args],capture_output=True,timeout=5)
        require(p.returncode==0 and p.stdout.strip()==b"DENIED_ZERO_OUTPUT" and not p.stderr,name)
        print("PASS",name)
print("11/11 synthetic direct HTTPS transport cases passed")
