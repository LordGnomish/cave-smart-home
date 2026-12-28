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

def chain_fixtures(d):
    # Independently created fictional trust anchor. No certificate comes from a peer.
    root=d/"chain-root.pem"; inter=d/"inter.pem"
    openssl("req","-x509","-newkey","rsa:2048","-nodes","-days","2","-subj","/CN=Fixture Chain Root","-addext","basicConstraints=critical,CA:TRUE,pathlen:1","-addext","keyUsage=critical,keyCertSign,cRLSign","-keyout",str(d/"chain-root.key"),"-out",str(root))
    openssl("req","-newkey","rsa:2048","-nodes","-subj","/CN=Fixture Intermediate","-keyout",str(d/"inter.key"),"-out",str(d/"inter.csr"))
    (d/"inter.ext").write_text("basicConstraints=critical,CA:TRUE,pathlen:0\nkeyUsage=critical,keyCertSign,cRLSign\nsubjectKeyIdentifier=hash\nauthorityKeyIdentifier=keyid,issuer\n")
    openssl("x509","-req","-in",str(d/"inter.csr"),"-CA",str(root),"-CAkey",str(d/"chain-root.key"),"-CAcreateserial","-days","2","-extfile",str(d/"inter.ext"),"-out",str(inter))
    (d/"issued").mkdir(); (d/"index.txt").write_text(""); (d/"serial").write_text("1000\n")
    def leaf(stem,san,expired=False):
        key=d/(stem+".key"); csr=d/(stem+".csr"); cert=d/(stem+".pem")
        # A matching CN must not rescue a mismatched SAN.
        openssl("req","-newkey","rsa:2048","-nodes","-subj",f"/CN={HOST}","-keyout",str(key),"-out",str(csr))
        conf=d/(stem+".cnf")
        conf.write_text(f"""[ca]
default_ca=fixture
[fixture]
database={d/"index.txt"}
new_certs_dir={d/"issued"}
certificate={inter}
private_key={d/"inter.key"}
serial={d/"serial"}
default_md=sha256
default_days=1
policy=policy
unique_subject=no
x509_extensions=leaf
[policy]
commonName=supplied
[leaf]
basicConstraints=critical,CA:FALSE
keyUsage=critical,digitalSignature,keyEncipherment
extendedKeyUsage=serverAuth
subjectAltName=DNS:{san}
subjectKeyIdentifier=hash
authorityKeyIdentifier=keyid,issuer
""")
        dates=["-startdate","20200101000000Z","-enddate","20210101000000Z"] if expired else ["-days","1"]
        openssl("ca","-batch","-config",str(conf),"-in",str(csr),"-out",str(cert),"-notext",*dates)
        chain=d/(stem+"-chain.pem"); chain.write_bytes(cert.read_bytes()+inter.read_bytes())
        return cert,key,chain
    valid=leaf("chain-valid",HOST)
    wrong=leaf("chain-wrong-san","other.fixture.test")
    expired=leaf("chain-expired",HOST,True)
    # Verify chain without hostname only as an offline diagnostic, never as the HTTPS client.
    openssl("verify","-purpose","sslserver","-CAfile",str(root),"-no-CApath","-no-CAstore","-untrusted",str(inter),str(wrong[0]))
    def ctx(item,with_inter=True):
        c=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        c.minimum_version=ssl.TLSVersion.TLSv1_2
        c.load_cert_chain(item[2] if with_inter else item[0],item[1])
        return c
    return ctx(valid),ctx(valid,False),ctx(wrong),ctx(expired)

def require(cond,case):
    if not cond: raise AssertionError(case)

def response(body=BODY,status=b"200 OK",extras=b"",n=None):
    if n is None:n=len(body)
    return b"HTTP/1.1 "+status+b"\r\nContent-Type: application/json\r\nContent-Length: "+str(n).encode()+b"\r\nConnection: close\r\n"+extras+b"\r\n"+body

def run(d,ctx,name,wire,good=False,host=HOST,ca="ca.pem",expect_request=True,op="normal"):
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
                            if op in ("on","off"):
                                head,body=req.split(b"\r\n\r\n",1)
                                sizes=[line.split(b":",1)[1].strip() for line in head.split(b"\r\n")[1:] if line.lower().startswith(b"content-length:")]
                                require(len(sizes)==1,(name,"missing length"))
                                size=int(sizes[0]);require(0<size<=64,(name,"length"))
                                while len(body)<size:
                                    data=conn.recv(64)
                                    if not data:break
                                    body+=data
                                req=head+b"\r\n\r\n"+body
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
    keylog=d/"synthetic-keylog.txt"
    p=subprocess.run([BIN,host,UUID,str(d/ca),str(d/"empty-ca"),op],capture_output=True,timeout=5,env=dict(os.environ,https_proxy="http://127.0.0.1:1",HTTPS_PROXY="http://127.0.0.1:1",SSL_CERT_FILE=str(d/"ca.pem"),SSL_CERT_DIR=str(d/"empty-ca"),SSLKEYLOGFILE=str(keylog)))
    require(not keylog.exists() or not any(line.strip() and not line.startswith("#") for line in keylog.read_text().splitlines()),(name,"TLS secret logging"))
    th.join(5)
    require(not th.is_alive() and not errors,(name,'fixture server',errors,'alive',th.is_alive()))
    require(p.returncode==0 and p.stdout.strip()==((b"ACK_ONLY_FIXTURE" if op in ("on","off") else b"VERIFIED_FIXTURE") if good else b"DENIED_ZERO_OUTPUT") and not p.stderr,(name,"client status",p.returncode,p.stdout,p.stderr))
    if expect_request:
        require(len(seen)==1 and seen[0].split(b"\r\n")[0]==(PATH.replace(b"GET ",b"PUT ",1) if op in ("on","off") else PATH),name)
        require(b"\r\nhue-application-key: synthetic-key\r\n" in seen[0].lower(),name)
        if op in ("on","off"):
            h,b=seen[0].split(b"\r\n\r\n",1)
            require(b==b'{"on":{"on":'+(b"true" if op=="on" else b"false")+b"}}",name)
            require(b"\r\ncontent-type: application/json" in h.lower(),name)
    else:require(not seen,name)
    print("PASS",name)

def no_key_cases(d,contexts,bin_path):
    # Every fixture uses a fresh numeric loopback socket. Client cannot choose host or port.
    def mk_simple(stem,san=None):
        key=d/(stem+".key"); csr=d/(stem+".csr"); cert=d/(stem+".pem")
        openssl("req","-newkey","rsa:2048","-nodes","-subj",f"/CN={HOST}","-keyout",str(key),"-out",str(csr))
        ext=d/(stem+".ext")
        ext.write_text("basicConstraints=critical,CA:FALSE\nkeyUsage=digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\n"+(f"subjectAltName={san}\n" if san else ""))
        openssl("x509","-req","-in",str(csr),"-CA",str(d/"ca.pem"),"-CAkey",str(d/"ca.key"),"-CAcreateserial","-days","1","-extfile",str(ext),"-out",str(cert))
        c=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER);c.minimum_version=ssl.TLSVersion.TLSv1_2
        c.load_cert_chain(cert,key)
        return c
    def probe(name,context,ca,good=False,stall=False):
        # TLS 1.3 post-handshake tickets are unnecessary in a one-shot fixture.
        # Avoid a server-side write racing the intentional immediate client close.
        if context is not None: context.num_tickets=0
        listener=socket.socket();listener.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
        listener.bind(("127.0.0.1",18444));listener.listen(2);listener.settimeout(4)
        handshakes=[];data=[];extra=[];errors=[]
        def server():
            try:
                raw,_=listener.accept()
                with raw:
                    raw.settimeout(3)
                    if stall:
                        time.sleep(2.4)
                    else:
                        try:
                            with context.wrap_socket(raw,server_side=True) as conn:
                                handshakes.append(conn.getpeercert())
                                try:data.append(conn.recv(4096))
                                except (ConnectionResetError,ssl.SSLEOFError):data.append(b"")
                        except (ssl.SSLError,ConnectionResetError,BrokenPipeError):
                            if good:errors.append("unexpected TLS rejection")
                listener.settimeout(.1)
                try:
                    raw,_=listener.accept();raw.close();extra.append(True)
                except socket.timeout:pass
            except Exception as e:errors.append(type(e).__name__)
            finally:listener.close()
        th=threading.Thread(target=server);th.start()
        env=dict(os.environ,SSL_CERT_FILE=str(d/"chain-root.pem"),SSL_CERT_DIR=str(d/"empty-ca"),HTTPS_PROXY="http://127.0.0.1:1")
        start=time.monotonic();p=subprocess.run([bin_path,str(d/ca)],capture_output=True,timeout=4,env=env);elapsed=time.monotonic()-start
        th.join(5)
        require(not th.is_alive() and not errors and not extra and all(x==b"" for x in data),(name,errors,extra,data))
        if good:
            require(p.returncode==0 and p.stdout.strip()==b"synthetic TLS handshake verified" and not p.stderr and handshakes==[None] and data==[b""],(name,p,handshakes,data))
        else:
            require(p.returncode==1 and not p.stdout and bool(p.stderr),(name,p))
        require(elapsed<3,(name,elapsed))
        print("PASS no-key",name)
    valid,missing,wrong,expired=contexts
    probe("valid chain",valid,"chain-root.pem",True)
    probe("missing intermediate",missing,"chain-root.pem")
    probe("wrong SAN",wrong,"chain-root.pem")
    probe("unrelated CA despite default env",valid,"wrong.pem")
    probe("expired certificate",expired,"chain-root.pem")
    wildcard=mk_simple("wildcard","DNS:*.fixture.test")
    cn=mk_simple("cn-only")
    iponly=mk_simple("ip-only","IP:127.0.0.1")
    probe("wildcard SAN",wildcard,"ca.pem")
    probe("CN only",cn,"ca.pem")
    probe("IP SAN only",iponly,"ca.pem")
    # Exercise the actual key-bearing C GET, not just the preflight connection.
    run(d,wildcard,"GET wildcard-only SAN denied before HTTP",response(),expect_request=False)
    run(d,cn,"GET CN-only denied before HTTP",response(),expect_request=False)
    run(d,iponly,"GET IP-only SAN denied before HTTP",response(),expect_request=False)
    mixed=mk_simple("mixed-san",f"DNS:{HOST},DNS:*.unrelated.test")
    run(d,mixed,"GET exact SAN with unrelated wildcard",response(),good=True)
    optional=mk_simple("optional-client",f"DNS:{HOST}")
    optional.load_verify_locations(cafile=str(d/"ca.pem"));optional.verify_mode=ssl.CERT_OPTIONAL
    probe("optional client certificate remains absent",optional,"ca.pem",True)
    probe("absolute deadline stalled handshake",None,"ca.pem",stall=True)
    p=subprocess.run([bin_path,str(d/"ca.pem"),"override"],capture_output=True,timeout=4)
    require(p.returncode==2 and not p.stdout,"no-key extra argv")
    print("PASS no-key extra argv denied")
    print("11/11 synthetic no-key TLS preflight cases passed; zero application data")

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
    valid_chain,missing_inter,wrong_san,expired_chain=chain_fixtures(d)
    run(d,valid_chain,"trusted intermediate + matching SAN",response(),good=True,ca="chain-root.pem")
    run(d,missing_inter,"missing intermediate",response(),ca="chain-root.pem",expect_request=False)
    run(d,wrong_san,"valid chain but mismatched SAN with matching CN",response(),ca="chain-root.pem",expect_request=False)
    run(d,valid_chain,"valid chain but unrelated trust anchor",response(),ca="wrong.pem",expect_request=False)
    run(d,expired_chain,"expired leaf",response(),ca="chain-root.pem",expect_request=False)
    ack=json.dumps({"errors":[],"data":[{"rid":UUID,"rtype":"light"}]}).encode()
    run(d,ctx,"PUT on exact fixed wire ACK only",response(ack),good=True,op="on")
    run(d,ctx,"PUT off exact fixed wire ACK only",response(ack),good=True,op="off")
    run(d,ctx,"PUT wrong CA contains no HTTP",response(ack),op="on",ca="wrong.pem",expect_request=False)
    run(d,wrong_san,"PUT wrong SAN contains no HTTP",response(ack),op="off",ca="chain-root.pem",expect_request=False)
    run(d,ctx,"PUT redirect denied no repeat",response(ack,status=b"302 Found",extras=b"Location: https://bridge.fixture.test:18443/forbidden\r\n"),op="on")
    badacks=[b'{"errors":[{}],"data":[]}',b'{"errors":[],"data":[]}',ack.replace(UUID.encode(),b"00000000-0000-4000-8000-000000000002"),ack.replace(b'"light"',b'"device"'),b'{"errors":[],"errors":[],"data":[]}',ack[:-1]+b',"extra":true}',ack+b" garbage"]
    for i,invalid in enumerate(badacks):run(d,ctx,f"PUT invalid ACK {i}",response(invalid),op="on")
    print("12/12 synthetic fixed PUT/ACK cases passed; ACK not state proof")
    require(len(sys.argv)==3,"expected both fixture binaries")
    no_key_cases(d,(valid_chain,missing_inter,wrong_san,expired_chain),str(pathlib.Path(sys.argv[2]).resolve()))
print("20/20 synthetic direct HTTPS transport cases passed")
