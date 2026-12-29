//! Tests with an invented bridge: a TLS server at 127.0.0.1 in a thread of its own.

use crate::{Question::*, Refusal::*, *};
use graviola::hashing::{Hash, Sha256};
use rcgen::{ExtendedKeyUsagePurpose::*, date_time_ymd as date, *};
use rustls::{pki_types::CertificateDer, server::*, sign, version::*};
use std::{env::current_exe, fs::*, net::TcpListener, os::unix::fs::*, process::*, time::*};

const NUMBER: &str = "ecb5fafffe000001";
const OTHER: &str = "ecb5fafffe000002";
const KEY: &str = "invented-key-of-the-tests";
const HEAD: &str = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n";
const GOOD: [&str; 2] = [HEAD, "Content-Length: 2\r\n\r\n[]"];
const AUTHORITY: IsCa = IsCa::Ca(BasicConstraints::Unconstrained);
const BRIDGE: IsCa = IsCa::ExplicitNoCa;
/// Somebody with a key and a certificate for it.
type Owner = CertifiedIssuer<'static, KeyPair>;
/// The certificates that a server shows, and the key that it really has.
type Shown = (Vec<CertificateDer<'static>>, Vec<u8>);
type Said = Result<Vec<u8>, Refusal>;

/// What stands in the certificate of a real bridge, or of its maker.
fn paper(name: &str, is_ca: IsCa) -> CertificateParams {
    let mut paper = CertificateParams::default();
    paper.distinguished_name.push(DnType::CommonName, name);
    paper.extended_key_usages = vec![ServerAuth];
    paper.is_ca = is_ca;
    paper
}

/// Makes a new key and a certificate for it. The maker signs it, or it signs itself.
fn sign(paper: CertificateParams, maker: Option<&Owner>) -> Owner {
    let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
    match maker {
        Some(maker) => CertifiedIssuer::signed_by(paper, key, maker).unwrap(),
        None => CertifiedIssuer::self_signed(paper, key).unwrap(),
    }
}

fn maker() -> Owner {
    sign(paper("root-bridge", AUTHORITY), None)
}

fn chain(owners: &[&Owner]) -> Shown {
    let chain = owners.iter().map(|owner| owner.der().clone()).collect();
    (chain, owners[0].key().serialize_der())
}

/// Writes the four files of an owner who trusts this maker, changes something, and loads them.
fn load(maker: &Owner, change: impl Fn(&Path)) -> Result<Bridge, Refusal> {
    let name = format!("{}-{:?}", id(), thread::current().id());
    let at = &current_exe().unwrap().with_file_name(name);
    create_dir(at).unwrap();
    let sum = Sha256::hash(maker.der());
    let sum: String = sum.as_ref().iter().map(|byte| format!("{byte:02x}")).collect();
    let binding = format!(r#"{{"ip": "192.168.0.2", "port": 443, "bridge_id": "{NUMBER}"}}"#);
    write(at.join("ca.pem"), maker.pem()).unwrap();
    write(at.join("ca.sha256"), sum + "\n").unwrap();
    write(at.join("binding.json"), binding).unwrap();
    write(at.join("app.key"), KEY.to_owned() + "\n").unwrap();
    set_permissions(at.join("app.key"), Permissions::from_mode(0o600)).unwrap();
    change(at);
    let bridge = Bridge::from_folder(at);
    remove_dir_all(at).unwrap();
    bridge
}

/// Changes something in the files, and gives the reason why they are not taken.
fn refused(change: impl Fn(&Path)) -> Refusal {
    load(&maker(), change).unwrap_err()
}

fn edit(at: &Path, name: &str, old: &str, new: &str) {
    let text = read_to_string(at.join(name)).unwrap();
    write(at.join(name), text.replace(old, new)).unwrap();
}

/// Asks an invented bridge that answers in pieces. A slow one gets only the first question.
fn ask(show: impl Fn(&Owner) -> Shown, pieces: &[&'static str], pause: u64) -> Said {
    let (maker, pause) = (maker(), Duration::from_millis(pause));
    let mut bridge = load(&maker, |_| {}).unwrap();
    let runs = [(Lights, &TLS12), (Rooms, &TLS13), (Devices, &TLS12), (Connections, &TLS13)];
    let runs = runs.into_iter().take(if pause.is_zero() { 4 } else { 1 });
    let said = runs.map(|(question, tls)| {
        // Each time there is a new certificate with a new key, as after an update of the bridge.
        let ((chain, key), pieces) = (show(&maker), pieces.to_vec());
        let provider = Arc::new(default_provider());
        let key = provider.key_provider.load_private_key(key.try_into().unwrap()).unwrap();
        let shown = sign::SingleCertAndKey::from(sign::CertifiedKey::new(chain, key));
        let config = ServerConfig::builder_with_provider(provider).with_protocol_versions(&[tls]);
        let config = config.unwrap().with_no_client_auth().with_cert_resolver(Arc::new(shown));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        bridge.address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let socket = listener.accept().unwrap().0;
            let mut seen = vec![0; 2000];
            let count = socket.peek(&mut seen).unwrap();
            assert!(!String::from_utf8_lossy(&seen[..count]).contains(KEY), "the key is too early");
            thread::sleep(3 * pause);
            let mut talk = StreamOwned::new(ServerConnection::new(config.into()).unwrap(), socket);
            let count = talk.read(&mut seen).unwrap_or(0);
            let _ = pieces.iter().try_for_each(|piece| {
                thread::sleep(pause);
                talk.write_all(piece.as_bytes())
            });
            String::from_utf8(seen[..count].to_vec()).unwrap()
        });
        let start = Instant::now();
        let said = bridge.ask(question);
        assert!(start.elapsed().as_secs() < 11, "the time limit is for everything together");
        let seen = if said == Err(NoProof) { String::new() } else { bridge.request(question) };
        assert_eq!(server.join().unwrap(), seen, "the HTTP that the bridge has seen");
        said
    });
    said.reduce(|one, two| (one == two).then_some(two).expect("the same each time")).unwrap()
}

/// Shows the certificate of a good bridge after a change.
fn with(change: impl Fn(&mut CertificateParams)) -> Said {
    let mut paper = paper(NUMBER, BRIDGE);
    change(&mut paper);
    ask(|maker| chain(&[&sign(paper.clone(), Some(maker))]), &GOOD, 0)
}

/// Shows a certificate with these common names.
fn named(names: &[&str]) -> Said {
    // rcgen takes each kind of name only once. So the second one is the common name by its number.
    let kinds = [DnType::CommonName, DnType::CustomDnType(vec![2, 5, 4, 3])];
    let names = || kinds.iter().cloned().zip(names);
    with(|it| names().for_each(|(kind, name)| it.distinguished_name.push(kind, *name)))
}

/// Asks a bridge that takes connections only after some seconds, and then says nothing.
fn late(seconds: u64) -> (Said, u64) {
    let queue = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut bridge = load(&maker(), |_| {}).unwrap();
    bridge.address = queue.local_addr().unwrap();
    let connect = || TcpStream::connect_timeout(&bridge.address, Duration::from_millis(200)).ok();
    let _full: Vec<_> = std::iter::from_fn(connect).collect();
    let start = Instant::now();
    let wait = move || thread::sleep(Duration::from_secs(seconds));
    thread::spawn(move || (wait(), queue.incoming().collect::<Vec<_>>()));
    (bridge.ask(Lights), start.elapsed().as_secs())
}

fn read(answer: &str) -> Said {
    answer::read(&mut answer.as_bytes())
}

/// Lists the files with this pattern in the source and in the built library, which is near us.
fn find(pattern: &str) -> String {
    let built = current_exe().unwrap().ancestors().nth(3).unwrap().to_owned();
    let mut grep = Command::new("grep");
    let grep = grep.args(["-rlaE", "--include=*.r[sl]*", pattern, "src"]).arg(built);
    String::from_utf8(grep.output().unwrap().stdout).unwrap()
}

/// Makes a test of each line.
macro_rules! tests {
    ($($name:ident: $got:expr => $want:expr;)*) => { $(#[test] fn $name() { assert_eq!($got, $want); })* };
}

tests! {
    the_number_in_small_letters_and_a_new_certificate_each_time: named(&[NUMBER]) => Ok(b"[]".into());
    the_number_in_capital_letters: named(&["ECB5FAFFFE000001"]) => Ok(b"[]".into());
    another_bridge_of_the_same_maker: named(&[OTHER]) => Err(NoProof);
    two_common_names_the_right_one_first_and_last: [[NUMBER, OTHER], [OTHER, NUMBER]].map(|names| named(&names)) => [const { Err(NoProof) }; 2];
    the_number_with_one_letter_more_one_less_or_a_zero_byte_inside: ["ecb5fafffe0000011", "0ecb5fafffe000001", "ecb5fafffe000001 ", "ecb5fafffe00000", "cb5fafffe000001", "ecb5fafffe000001\0x"]
        .map(|name| named(&[name])) => [const { Err(NoProof) }; 6];
    the_number_as_alternative_name_too: with(|it| it.subject_alt_names = vec![SanType::DnsName(NUMBER.try_into().unwrap())]) => Ok(b"[]".into());
    the_right_alternative_name_and_one_of_another_kind: with(|it| it.subject_alt_names = vec![SanType::DnsName(NUMBER.try_into().unwrap()), SanType::IpAddress([192, 168, 0, 2].into())]) => Err(NoProof);
    another_alternative_name: with(|it| it.subject_alt_names = vec![SanType::DnsName(OTHER.try_into().unwrap())]) => Err(NoProof);
    another_bridge_with_a_strange_kind_of_name: with(|it| it.distinguished_name.push(DnType::CommonName, DnValue::Ia5String(OTHER.try_into().unwrap()))) => Err(NoProof);
    good_for_a_client: with(|it| it.extended_key_usages = vec![ClientAuth]) => Err(NoProof);
    an_authority_itself: with(|it| it.is_ca = AUTHORITY) => Err(NoProof);
    expired: with(|it| it.not_after = date(1970, 1, 1) + UNIX_EPOCH.elapsed().unwrap() - Duration::from_secs(60)) => Err(NoProof);
    not_valid_yet: with(|it| it.not_before = date(1970, 1, 1) + UNIX_EPOCH.elapsed().unwrap() + Duration::from_secs(600)) => Err(NoProof);
    an_authority_in_between: ask(|maker| { let it = sign(paper(OTHER, AUTHORITY), Some(maker)); chain(&[&sign(paper(NUMBER, BRIDGE), Some(&it)), &it]) }, &GOOD, 0) => Ok(b"[]".into());
    another_bridge_in_between: ask(|maker| { let it = sign(paper(OTHER, BRIDGE), Some(maker)); chain(&[&sign(paper(NUMBER, BRIDGE), Some(&it)), &it]) }, &GOOD, 0) => Err(NoProof);
    another_authority: ask(|_| { let it = maker(); chain(&[&sign(paper(NUMBER, BRIDGE), Some(&it)), &it]) }, &GOOD, 0) => Err(NoProof);
    no_certificate: ask(|_| (vec![], chain(&[&maker()]).1), &GOOD, 0) => Err(NoProof);
    without_the_key_of_the_bridge: ask(|it| (chain(&[&sign(paper(NUMBER, BRIDGE), Some(it))]).0, chain(&[&maker()]).1), &GOOD, 0) => Err(NoProof);
    signed_by_itself: ask(|_| chain(&[&sign(paper(NUMBER, BRIDGE), None)]), &GOOD, 0) => Err(NoProof);
    signed_by_itself_and_trusted_by_the_owner: load(&sign(paper(NUMBER, BRIDGE), None), |_| {}).unwrap_err() => BadAuthority;
    two_authorities_in_ca_pem: refused(|at| write(at.join("ca.pem"), read_to_string(at.join("ca.pem")).unwrap().repeat(2)).unwrap()) => BadAuthority;
    another_checksum: refused(|at| edit(at, "ca.sha256", "", "0")) => BadAuthority;
    ca_pem_ca_sha256_binding_json_or_the_key_as_a_link: ["ca.pem", "ca.sha256", "binding.json", "app.key"]
        .map(|name| refused(|at| rename(at.join(name), at.join("text")).and_then(|()| symlink("text", at.join(name))).unwrap())) => [BadAuthority, BadAuthority, BadBinding, BadKey];
    the_key_with_a_second_name: refused(|at| hard_link(at.join("app.key"), at.join("text")).unwrap()) => BadKey;
    the_key_readable_for_others: [0o640, 0o604].map(|rights| refused(|at| set_permissions(at.join("app.key"), Permissions::from_mode(rights)).unwrap())) => [BadKey, BadKey];
    the_other_files_writable_for_others: [("ca.pem", 0o664), ("ca.sha256", 0o646), ("binding.json", 0o664)].map(|(name, rights)| refused(|at| set_permissions(at.join(name), Permissions::from_mode(rights)).unwrap())) => [BadAuthority, BadAuthority, BadBinding];
    no_key_or_one_with_a_line_end_inside: [(KEY, ""), ("-key", "\nkey")].map(|(old, new)| refused(|at| edit(at, "app.key", old, new))) => [BadKey, BadKey];
    an_address_that_is_not_private: ["192.0.2.1", "127.0.0.1", "172.32.0.1", "169.254.0.1"].map(|ip| refused(|at| edit(at, "binding.json", "192.168.0.2", ip))) => [AddressNotPrivate; 4];
    a_number_that_is_not_one: ["", "ecb5fafffe00000", "ecb5fafffe0000011", "ecb5fafffe00000g"].map(|number| refused(|at| edit(at, "binding.json", NUMBER, number))) => [BadBinding; 4];
    a_name_instead_of_an_address: refused(|at| edit(at, "binding.json", "192.168.0.2", "bridge.example.com")) => BadBinding;
    a_port_that_is_not_there_or_cannot_be: ["null", "0", "65536"].map(|port| refused(|at| edit(at, "binding.json", "443", port))) => [BadBinding; 3];
    // This runs the next test once more. graviola has a switch for an old processor, but not in a release.
    an_old_processor: String::from_utf8_lossy(&Command::new(current_exe().unwrap()).args(["--exact", "tests::what_debug_prints"])
        .env("GRAVIOLA_CPU_DISABLE_aes", "1").output().unwrap().stdout).contains("OldProcessor") => cfg!(debug_assertions);
    what_debug_prints: format!("{:?}", load(&maker(), |_| {}).unwrap()) => "Bridge";
    the_four_questions: [Lights, Rooms, Devices, Connections].map(|it| load(&maker(), |_| {}).unwrap().request(it)) => ["light", "room", "device", "zigbee_connectivity"].map(|name|
        format!("GET /clip/v2/resource/{name} HTTP/1.1\r\nHost: 192.168.0.2\r\nhue-application-key: {KEY}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"));
    // The brackets keep these patterns from finding themselves. The first line shows that the search works.
    where_get_stands: ["src/lib.rs\n", ".rlib\n"].map(|end| find("G[E]T /clip").contains(end)) => [true, true];
    no_other_method: find("(P[O]ST|P[U]T|P[A]TCH|D[E]LETE|H[E]AD|O[P]TIONS|C[O]NNECT|T[R]ACE) /|\"(P[O]ST|P[U]T|P[A]TCH|D[E]LETE|H[E]AD|O[P]TIONS|C[O]NNECT|T[R]ACE)") => "";
    nothing_from_the_environment: find("K[e]yLogFile|env::v[a]r") => "";
    no_file_is_written: find("fs::w[r]ite|File::c[r]eate|[.]write\\(t[r]ue") => "";
    a_body_in_chunks: read(&format!("{HEAD}Transfer-Encoding: chunked\r\n\r\n1\r\n[\r\n1\r\n]\r\n0\r\n\r\n")) => Ok(b"[]".into());
    a_redirect: read(&GOOD.concat().replace("200 OK", "302 Found")) => Err(Redirect);
    a_status_206_401_and_500: ["206 Partial Content", "401 Unauthorized", "500 Internal Server Error"].map(|status| read(&GOOD.concat().replace("200 OK", status))) => [const { Err(OtherStatus) }; 3];
    a_header_twice: read(&GOOD.concat().replace("Content-Length", "content-type: application/json\r\nContent-Length")) => Err(HeaderTwice);
    another_content_type: read(&GOOD.concat().replace("json", "json-seq")) => Err(OtherContent);
    exactly_a_mebibyte: read(&format!("{HEAD}Content-Length: 1048576\r\n\r\n[]{}", " ".repeat(1048574))).map(|document| document.len()) => Ok(1048576);
    a_length_with_a_sign: ["+2", "-2", "2,2", ""].map(|length| read(&GOOD.concat().replace(": 2", &format!(": {length}")))) => [const { Err(BadAnswer) }; 4];
    a_length_and_chunks_or_another_encoding: ["Content-Length: 2\r\nTransfer-Encoding: chunked", "Transfer-Encoding: gzip, chunked"].map(|how| read(&format!("{HEAD}{how}\r\n\r\n2\r\n[]\r\n0\r\n\r\n"))) => [const { Err(BadAnswer) }; 2];
    more_than_a_mebibyte_with_a_length_and_in_chunks: [GOOD.concat().replace(": 2", ": 1048577"), format!("{HEAD}Transfer-Encoding: chunked\r\n\r\n100000\r\n{}\r\n1\r\n", " ".repeat(0x100000))].map(|it| read(&it)) => [const { Err(TooLong) }; 2];
    cut_off_with_a_length_and_in_chunks: [GOOD.concat().replace(": 2", ": 3"), format!("{HEAD}Transfer-Encoding: chunked\r\n\r\n2\r\n[]\r\n")].map(|it| read(&it)) => [const { Err(CutOff) }; 2];
    a_chunk_with_a_wrong_size_and_without_one: ["1\r\n12\r\n0", "3\r\n[]\r\n0", "2\r\n[]\r\n"].map(|body| read(&format!("{HEAD}Transfer-Encoding: chunked\r\n\r\n{body}\r\n\r\n"))) => [const { Err(BadAnswer) }; 3];
    not_json: read(&GOOD.concat().replace("[]", "[}")) => Err(BadAnswer);
    bytes_after_the_end: ask(|maker| chain(&[&sign(paper(NUMBER, BRIDGE), Some(maker))]), &[GOOD[0], GOOD[1], " "], 50) => Err(BadAnswer);
    a_bridge_that_does_not_hang_up: ask(|maker| chain(&[&sign(paper(NUMBER, BRIDGE), Some(maker))]), &[GOOD[0], GOOD[1], "", "", ""], 1500) => Ok(b"[]".into());
    one_byte_each_second: ask(|maker| chain(&[&sign(paper(NUMBER, BRIDGE), Some(maker))]), &HEAD.split("").collect::<Vec<_>>(), 1000) => Err(TooLate);
    an_endless_line: ask(|maker| chain(&[&sign(paper(NUMBER, BRIDGE), Some(maker))]), &[&*"x".repeat(1 << 20).leak(); 99], 100) => Err(CutOff);
    nobody_takes_the_connection: late(99) => (Err(NoConnection), 10);
    a_late_connection_and_then_silence: late(1) => (Err(TooLate), 10);
}
