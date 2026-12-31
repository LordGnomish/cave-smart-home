//! Tests with an invented bridge: a TLS server at 127.0.0.1 in a thread of its own.

use crate::{Question::*, Refusal::*, *};
use graviola::hashing::{Hash, Sha256};
use rcgen::{CertificateParams as Paper, ExtendedKeyUsagePurpose::*, date_time_ymd as date, *};
use rustls::{pki_types::CertificateDer, server::*, sign, version::*};
use std::{env::current_exe, fs::*, net::TcpListener, os::unix::fs::*, process::*, time::*};

const NUMBER: &str = "ecb5fafffe000001";
const OTHER: &str = "ecb5fafffe000002";
const KEY: &str = "invented-key-of-the-tests";
const OWNER_LIST: &str =
    r#"{"things":[{"thing":"t0","lamp":"00000000-0000-4000-8000-000000000000"}]}"#;
const SAFE_LIST: &str =
    "things: it has to be an ordinary file of ours or root's that nobody else can write";
const HEAD: &str = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n";
const GOOD: [&str; 2] = [HEAD, "Content-Length: 2\r\n\r\n[]"];
const AUTHORITY: IsCa = IsCa::Ca(BasicConstraints::Unconstrained);
const BRIDGE: IsCa = IsCa::ExplicitNoCa;
type Owner = CertifiedIssuer<'static, KeyPair>;
/// The certificates that a server shows, and the key that it really has.
type Shown = (Vec<CertificateDer<'static>>, Vec<u8>);
type Said = Result<Vec<u8>, Refusal>;

/// Makes a new key, and a certificate for it like the one of a real bridge or of its maker.
fn sign(name: &str, is_ca: IsCa, maker: Option<&Owner>, change: impl Fn(&mut Paper)) -> Owner {
    let mut paper = Paper::default();
    paper.distinguished_name.push(DnType::CommonName, name);
    paper.extended_key_usages = vec![ServerAuth];
    paper.is_ca = is_ca;
    change(&mut paper);
    let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
    match maker {
        Some(maker) => CertifiedIssuer::signed_by(paper, key, maker).unwrap(),
        None => CertifiedIssuer::self_signed(paper, key).unwrap(),
    }
}

fn maker() -> Owner {
    sign("root-bridge", AUTHORITY, None, |_| {})
}

fn chain(owners: &[&Owner]) -> Shown {
    let chain = owners.iter().map(|owner| owner.der().clone()).collect();
    (chain, owners[0].key().serialize_der())
}

/// Writes the four files of an owner who trusts this maker, changes something, and loads them.
fn load(maker: &Owner, change: impl Fn(&Path)) -> Result<Bridge, Refusal> {
    let at = current_exe().unwrap().with_file_name(format!("{}{:?}", id(), thread::current().id()));
    DirBuilder::new().mode(0o700).create(&at).unwrap();
    let sum = Sha256::hash(maker.der());
    let sum: String = sum.as_ref().iter().map(|byte| format!("{byte:02x}")).collect();
    let binding = format!(r#"{{"ip": "192.168.0.2", "port": 443, "bridge_id": "{NUMBER}"}}"#);
    write(at.join("ca.pem"), maker.pem()).unwrap();
    write(at.join("ca.sha256"), sum + "\n").unwrap();
    write(at.join("binding.json"), binding).unwrap();
    write(at.join("app.key"), KEY.to_owned() + "\n").unwrap();
    set_permissions(at.join("app.key"), Permissions::from_mode(0o600)).unwrap();
    change(&at);
    let bridge = Bridge::from_folder(&at);
    remove_dir_all(at).unwrap();
    bridge
}

/// Changes one of the files, or the folder if there is no name, and gives the reason for a no.
fn refused(name: &str, change: impl Fn(&Path)) -> Option<Refusal> {
    load(&maker(), |at| change(&at.join(name))).err()
}

fn edited(name: &str, old: &str, new: &str) -> Option<Refusal> {
    refused(name, |it| write(it, read_to_string(it).unwrap().replace(old, new)).unwrap())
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

fn with(change: impl Fn(&mut Paper)) -> Said {
    ask(|maker| chain(&[&sign(NUMBER, BRIDGE, Some(maker), &change)]), &GOOD, 0)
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

fn read(old: &str, new: &str) -> Said {
    answer::read(&mut GOOD.concat().replace(old, new).as_bytes())
}

/// Lists the files with this pattern in the source and in the built library, which is near us.
fn find(pattern: &str) -> String {
    let built = current_exe().unwrap().ancestors().nth(3).unwrap().to_owned();
    let how = ["-rlaE", "--include=*.r[sl]*", pattern, "src"];
    String::from_utf8(Command::new("grep").args(how).arg(built).output().unwrap().stdout).unwrap()
}

/// Makes a test of each line. A test that takes too long has failed as well.
macro_rules! tests {
    ($($name:ident: $got:expr => $want:expr;)*) => { $(#[test] fn $name() {
        let (tell, end) = mpsc::channel();
        thread::spawn(move || (assert_eq!($got, $want), tell.send(())));
        end.recv_timeout(Duration::from_secs(30)).expect("it is right, and it does not hang");
    })* };
}

tests! {
    the_number_in_small_letters_and_a_new_certificate_each_time: with(|_| {}) => Ok(b"[]".into());
    the_number_in_capital_letters: with(|it| it.distinguished_name.push(DnType::CommonName, "ECB5FAFFFE000001")) => Ok(b"[]".into());
    another_bridge_of_the_same_maker: with(|it| it.distinguished_name.push(DnType::CommonName, OTHER)) => Err(NoProof);
    // rcgen takes each kind of name only once. So the second one is the common name by its number.
    two_common_names_the_right_one_first_and_last: [[NUMBER, OTHER], [OTHER, NUMBER]].map(|[one, two]| with(|it| { it.distinguished_name.push(DnType::CommonName, one); it.distinguished_name.push(DnType::CustomDnType(vec![2, 5, 4, 3]), two); })) => [const { Err(NoProof) }; 2];
    the_number_with_one_letter_more_one_less_or_a_zero_byte_inside: ["ecb5fafffe0000011", "0ecb5fafffe000001", "ecb5fafffe000001 ", "ecb5fafffe00000", "cb5fafffe000001", "ecb5fafffe000001\0x"].map(|name| with(|it| it.distinguished_name.push(DnType::CommonName, name))) => [const { Err(NoProof) }; 6];
    the_number_as_alternative_name_too: with(|it| it.subject_alt_names = vec![SanType::DnsName(NUMBER.try_into().unwrap())]) => Ok(b"[]".into());
    the_right_alternative_name_and_one_of_another_kind: with(|it| it.subject_alt_names = vec![SanType::DnsName(NUMBER.try_into().unwrap()), SanType::IpAddress([192, 168, 0, 2].into())]) => Err(NoProof);
    another_alternative_name: with(|it| it.subject_alt_names = vec![SanType::DnsName(OTHER.try_into().unwrap())]) => Err(NoProof);
    another_bridge_with_a_strange_kind_of_name: with(|it| it.distinguished_name.push(DnType::CommonName, DnValue::Ia5String(OTHER.try_into().unwrap()))) => Err(NoProof);
    good_for_a_client: with(|it| it.extended_key_usages = vec![ClientAuth]) => Err(NoProof);
    an_authority_itself: with(|it| it.is_ca = AUTHORITY) => Err(NoProof);
    expired: with(|it| it.not_after = date(1970, 1, 1) + UNIX_EPOCH.elapsed().unwrap() - Duration::from_secs(60)) => Err(NoProof);
    not_valid_yet: with(|it| it.not_before = date(1970, 1, 1) + UNIX_EPOCH.elapsed().unwrap() + Duration::from_secs(600)) => Err(NoProof);
    an_authority_and_another_bridge_in_between: [AUTHORITY, BRIDGE].map(|kind| ask(|maker| { let it = sign(OTHER, kind, Some(maker), |_| {}); chain(&[&sign(NUMBER, BRIDGE, Some(&it), |_| {}), &it]) }, &GOOD, 0)) => [Ok(b"[]".into()), Err(NoProof)];
    another_authority: ask(|_| { let it = maker(); chain(&[&sign(NUMBER, BRIDGE, Some(&it), |_| {}), &it]) }, &GOOD, 0) => Err(NoProof);
    no_certificate: ask(|_| (vec![], chain(&[&maker()]).1), &GOOD, 0) => Err(NoProof);
    without_the_key_of_the_bridge: ask(|it| (chain(&[&sign(NUMBER, BRIDGE, Some(it), |_| {})]).0, chain(&[&maker()]).1), &GOOD, 0) => Err(NoProof);
    signed_by_itself: ask(|_| chain(&[&sign(NUMBER, BRIDGE, None, |_| {})]), &GOOD, 0) => Err(NoProof);
    signed_by_itself_and_trusted_by_the_owner: load(&sign(NUMBER, BRIDGE, None, |_| {}), |_| {}).unwrap_err() => BadAuthority;
    two_authorities_in_ca_pem: refused("ca.pem", |it| write(it, read_to_string(it).unwrap().repeat(2)).unwrap()) => Some(BadAuthority);
    another_checksum: edited("ca.sha256", "\n", "0\n") => Some(BadAuthority);
    ca_pem_ca_sha256_binding_json_or_the_key_as_a_link: ["ca.pem", "ca.sha256", "binding.json", "app.key"].map(|name| refused(name, |it| { rename(it, it.with_file_name("text")).unwrap(); symlink("text", it).unwrap() })) => [BadAuthority, BadAuthority, BadBinding, BadKey].map(Some);
    the_key_with_a_second_name: refused("app.key", |it| hard_link(it, it.with_file_name("text")).unwrap()) => Some(BadKey);
    the_key_readable_for_others: [0o640, 0o604].map(|rights| refused("app.key", |it| set_permissions(it, Permissions::from_mode(rights)).unwrap())) => [Some(BadKey); 2];
    a_folder_or_a_file_that_others_may_write_in: [("", 0o770), ("", 0o702), ("ca.pem", 0o664), ("ca.sha256", 0o646), ("binding.json", 0o664)].map(|(name, rights)| refused(name, |it| set_permissions(it, Permissions::from_mode(rights)).unwrap())) => [BadFolder, BadFolder, BadAuthority, BadAuthority, BadBinding].map(Some);
    // Only root can give a file away. If somebody else runs this test, it says nothing.
    a_folder_or_a_file_of_another_user: ["", "ca.pem", "ca.sha256", "binding.json", "app.key"].map(|name| refused(name, |it| drop(chown(it, Some(1), None)))) => [BadFolder, BadAuthority, BadAuthority, BadBinding, BadKey].map(|why| (metadata("/proc/self").unwrap().uid() == 0).then_some(why));
    a_link_or_a_file_instead_of_the_folder: refused("link", |it| { symlink(".", it).unwrap(); assert_eq!([it.into(), it.join(""), it.join("."), it.with_file_name("ca.pem")].map(|path| Bridge::from_folder(&path).err()), [Some(BadFolder); 4]) }) => None;
    another_folder_in_its_place_in_between: refused("", |it| { let (folder, old) = (files::open_folder(it).unwrap(), it.with_extension("old")); rename(it, &old).unwrap(); create_dir(it).unwrap(); assert_eq!(files::read_key(&folder).unwrap(), KEY); remove_dir(it).unwrap(); rename(old, it).unwrap() }) => None;
    // Nobody writes into this pipe any more, but it still has the right key in it, because we keep it open.
    a_pipe_instead_of_the_key: refused("app.key", |it| { remove_file(it).unwrap(); Command::new("mkfifo").arg("-m600").arg(it).status().unwrap(); let mut pipe = File::options().read(true).append(true).open(it).unwrap(); pipe.write_all(KEY.as_bytes()).unwrap(); std::mem::forget(File::open(it).unwrap()) }) => Some(BadKey);
    a_file_of_64_kib_and_one_byte: [65536, 65537].map(|size| refused("ca.pem", |it| { let text = read_to_string(it).unwrap(); write(it, "\n".repeat(size - text.len()) + &text).unwrap() })) => [None, Some(BadAuthority)];
    a_key_of_257_signs_an_empty_one_and_one_with_a_line_end_inside: ["k".repeat(256), "k".repeat(257), "".into(), "in\nside".into()].map(|key| edited("app.key", KEY, &key)) => [None, Some(BadKey), Some(BadKey), Some(BadKey)];
    an_address_that_is_not_private_and_a_name_instead_of_one: ["192.0.2.1", "127.0.0.1", "172.32.0.1", "169.254.0.1", "bridge.example.com"].map(|ip| edited("binding.json", "192.168.0.2", ip)) => [AddressNotPrivate, AddressNotPrivate, AddressNotPrivate, AddressNotPrivate, BadBinding].map(Some);
    a_port_that_is_not_there_or_cannot_be: ["null", "0", "65536"].map(|port| edited("binding.json", "443", port)) => [Some(BadBinding); 3];
    a_number_that_is_not_one: ["", "ecb5fafffe00000", "ecb5fafffe0000011", "ecb5fafffe00000g"].map(|number| edited("binding.json", NUMBER, number)) => [Some(BadBinding); 4];
    one_field_more_and_one_twice: [r#", "id": 1}"#, r#", "port": 443}"#].map(|end| edited("binding.json", "}", end)) => [Some(BadBinding); 2];
    // This runs the next test once more. graviola has a switch for an old processor, but not in a release.
    an_old_processor: String::from_utf8_lossy(&Command::new(current_exe().unwrap()).args(["--exact", "tests::what_debug_prints"]).env("GRAVIOLA_CPU_DISABLE_aes", "1").output().unwrap().stdout).contains("OldProcessor") => cfg!(debug_assertions);
    what_debug_prints: format!("{:?}", load(&maker(), |_| {}).unwrap()) => "Bridge";
    the_four_questions: [Lights, Rooms, Devices, Connections].map(|it| load(&maker(), |_| {}).unwrap().request(it)) => ["light", "room", "device", "zigbee_connectivity"].map(|name| format!("GET /clip/v2/resource/{name} HTTP/1.1\r\nHost: 192.168.0.2\r\nhue-application-key: {KEY}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"));
    a_list_that_others_can_write_is_refused: refused("things.json", |it| { write(it, OWNER_LIST).unwrap(); set_permissions(it, Permissions::from_mode(0o622)).unwrap(); assert_eq!(things::Things::read_path(it).unwrap_err(), SAFE_LIST); }) => None;
    a_list_that_is_a_link_is_refused: refused("things-link.json", |it| { let target = it.with_file_name("things.json"); write(&target, OWNER_LIST).unwrap(); set_permissions(&target, Permissions::from_mode(0o600)).unwrap(); symlink(&target, it).unwrap(); assert_eq!(things::Things::read_path(it).unwrap_err(), SAFE_LIST); }) => None;
    // The brackets keep these patterns from finding themselves. That GET is found shows that the search works.
    no_other_method: (find("G[E]T /clip").contains(".rlib\n"), find("(P[O]ST|P[U]T|P[A]TCH|D[E]LETE|H[E]AD|O[P]TIONS|C[O]NNECT|T[R]ACE) /|\"(P[O]ST|P[U]T|P[A]TCH|D[E]LETE|H[E]AD|O[P]TIONS|C[O]NNECT|T[R]ACE)")) => (true, String::new());
    nothing_from_the_environment: find("K[e]yLogFile|env::v[a]r") => "";
    no_file_is_written: find("fs::w[r]ite|File::c[r]eate|[.]write\\(t[r]ue") => "";
    a_body_in_chunks: read(GOOD[1], "Transfer-Encoding: chunked\r\n\r\n1\r\n[\r\n1\r\n]\r\n0\r\n\r\n") => Ok(b"[]".into());
    a_redirect: read("200 OK", "302 Found") => Err(Redirect);
    a_status_206_401_and_500: ["206 Partial Content", "401 Unauthorized", "500 Internal Server Error"].map(|status| read("200 OK", status)) => [const { Err(OtherStatus) }; 3];
    a_header_twice: read("Content-Length", "content-type: application/json\r\nContent-Length") => Err(HeaderTwice);
    another_content_type: read("json", "json-seq") => Err(OtherContent);
    a_length_with_a_sign: ["+2", "-2", "2,2", ""].map(|length| read(": 2", &format!(": {length}"))) => [const { Err(BadAnswer) }; 4];
    a_length_and_chunks_or_another_encoding: ["Content-Length: 2\r\nTransfer-Encoding: chunked", "Transfer-Encoding: gzip, chunked"].map(|how| read(GOOD[1], &format!("{how}\r\n\r\n2\r\n[]\r\n0\r\n\r\n"))) => [const { Err(BadAnswer) }; 2];
    exactly_a_mebibyte: read(GOOD[1], &format!("Content-Length: 1048576\r\n\r\n[]{}", " ".repeat(1048574))).map(|document| document.len()) => Ok(1048576);
    more_than_a_mebibyte_with_a_length_and_in_chunks: [read(": 2", ": 1048577"), read(GOOD[1], &format!("Transfer-Encoding: chunked\r\n\r\n100000\r\n{}\r\n1\r\n", " ".repeat(0x100000)))] => [const { Err(TooLong) }; 2];
    cut_off_with_a_length_and_in_chunks: [read(": 2", ": 3"), read(GOOD[1], "Transfer-Encoding: chunked\r\n\r\n2\r\n[]\r\n")] => [const { Err(CutOff) }; 2];
    a_chunk_with_a_wrong_size_and_without_one: ["1\r\n12\r\n0", "3\r\n[]\r\n0", "2\r\n[]\r\n"].map(|body| read(GOOD[1], &format!("Transfer-Encoding: chunked\r\n\r\n{body}\r\n\r\n"))) => [const { Err(BadAnswer) }; 3];
    not_json_and_bytes_between_the_head_and_the_body: [read("[]", "[}"), read("\r\n\r\n", "\r\n\n[]\r\n\r\n")] => [const { Err(BadAnswer) }; 2];
    bytes_after_the_end: ask(|maker| chain(&[&sign(NUMBER, BRIDGE, Some(maker), |_| {})]), &[GOOD[0], GOOD[1], " "], 50) => Err(BadAnswer);
    a_bridge_that_does_not_hang_up: ask(|maker| chain(&[&sign(NUMBER, BRIDGE, Some(maker), |_| {})]), &[GOOD[0], GOOD[1], "", "", ""], 1500) => Ok(b"[]".into());
    one_byte_each_second: ask(|maker| chain(&[&sign(NUMBER, BRIDGE, Some(maker), |_| {})]), &HEAD.split("").collect::<Vec<_>>(), 1000) => Err(TooLate);
    an_endless_line: ask(|maker| chain(&[&sign(NUMBER, BRIDGE, Some(maker), |_| {})]), &[&*"x".repeat(1 << 20).leak(); 99], 100) => Err(CutOff);
    nobody_takes_the_connection: late(99) => (Err(NoConnection), 10);
    a_late_connection_and_then_silence: late(1) => (Err(TooLate), 10);
}
