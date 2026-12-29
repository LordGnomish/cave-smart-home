//! Tests with an invented bridge: a TLS server at 127.0.0.1 in a thread of its own.

use crate::{Question::*, Refusal::*, *};
use graviola::hashing::{Hash, Sha256};
use rcgen::{ExtendedKeyUsagePurpose::*, date_time_ymd as date, *};
use rustls::sign::{CertifiedKey, SingleCertAndKey};
use rustls::{pki_types::CertificateDer, server::*, version::*};
use std::{env::current_exe, fs::*, net::TcpListener, os::unix::fs::*, process, process::Command};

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
    let name = format!("{}-{:?}", process::id(), thread::current().id());
    let at = &current_exe().unwrap().with_file_name(name);
    create_dir(at).unwrap();
    let sum = Sha256::hash(maker.der());
    let sum = sum.as_ref().iter().map(|byte| format!("{byte:02x}")).collect();
    let binding = format!(r#"{{"ip": "192.168.0.2", "port": 443, "bridge_id": "{NUMBER}"}}"#);
    let files = [("ca.pem", maker.pem()), ("ca.sha256", sum), ("binding.json", binding)];
    for (name, text) in files.into_iter().chain([("app.key", KEY.to_owned())]) {
        write(at.join(name), text).unwrap();
    }
    set_permissions(at.join("app.key"), Permissions::from_mode(0o600)).unwrap();
    change(at);
    let bridge = Bridge::from_folder(at);
    remove_dir_all(at).unwrap();
    bridge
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
        let ((chain, key), pieces) = (show(&maker), pieces.to_vec());
        let provider = Arc::new(default_provider());
        let key = provider.key_provider.load_private_key(key.try_into().unwrap()).unwrap();
        let shown = SingleCertAndKey::from(CertifiedKey::new(chain, key));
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
    said.reduce(|one, next| if one == next { one } else { panic!("{one:?}, then {next:?}") })
        .unwrap()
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
    the_number_in_small_letters: named(&[NUMBER]) => Ok(b"[]".into());
    the_number_in_capital_letters: named(&["ECB5FAFFFE000001"]) => Ok(b"[]".into());
    another_bridge_of_the_same_maker: named(&[OTHER]) => Err(NoProof);
    two_common_names_the_right_one_first: named(&[NUMBER, OTHER]) => Err(NoProof);
    two_common_names_the_right_one_last: named(&[OTHER, NUMBER]) => Err(NoProof);
    the_number_with_one_letter_more: named(&["ecb5fafffe0000011"]) => Err(NoProof);
    the_number_with_one_letter_less: named(&["ecb5fafffe00000"]) => Err(NoProof);
    the_number_with_a_zero_byte_inside: named(&["ecb5fafffe000001\0x"]) => Err(NoProof);
    the_number_as_alternative_name_too: with(|it| it.subject_alt_names = vec![SanType::DnsName(NUMBER.try_into().unwrap())]) => Ok(b"[]".into());
    another_alternative_name: with(|it| it.subject_alt_names = vec![SanType::DnsName(OTHER.try_into().unwrap())]) => Err(NoProof);
    good_for_a_client: with(|it| it.extended_key_usages = vec![ClientAuth]) => Err(NoProof);
    an_authority_itself: with(|it| it.is_ca = AUTHORITY) => Err(NoProof);
    expired: with(|it| it.not_after = date(2026, 1, 1)) => Err(NoProof);
    not_valid_yet: with(|it| it.not_before = date(2090, 1, 1)) => Err(NoProof);
    an_authority_in_between: ask(|maker| { let it = sign(paper(OTHER, AUTHORITY), Some(maker)); chain(&[&sign(paper(NUMBER, BRIDGE), Some(&it)), &it]) }, &GOOD, 0) => Ok(b"[]".into());
    another_bridge_in_between: ask(|maker| { let it = sign(paper(OTHER, BRIDGE), Some(maker)); chain(&[&sign(paper(NUMBER, BRIDGE), Some(&it)), &it]) }, &GOOD, 0) => Err(NoProof);
    another_authority: ask(|_| chain(&[&sign(paper(NUMBER, BRIDGE), Some(&maker()))]), &GOOD, 0) => Err(NoProof);
    no_certificate: ask(|_| (vec![], chain(&[&maker()]).1), &GOOD, 0) => Err(NoProof);
    without_the_key_of_the_bridge: ask(|it| (chain(&[&sign(paper(NUMBER, BRIDGE), Some(it))]).0, chain(&[&maker()]).1), &GOOD, 0) => Err(NoProof);
    signed_by_itself: ask(|_| chain(&[&sign(paper(NUMBER, BRIDGE), None)]), &GOOD, 0) => Err(NoProof);
    signed_by_itself_and_trusted_by_the_owner: load(&sign(paper(NUMBER, BRIDGE), None), |_| {}).unwrap_err() => BadAuthority;
    another_checksum: load(&maker(), |at| edit(at, "ca.sha256", "", "0")).unwrap_err() => BadAuthority;
    ca_pem_ca_sha256_binding_json_or_the_key_as_a_link: ["ca.pem", "ca.sha256", "binding.json", "app.key"].map(|name| load(&maker(), |at| {
        rename(at.join(name), at.join("text")).unwrap();
        symlink(at.join("text"), at.join(name)).unwrap();
    }).unwrap_err()) => [BadAuthority, BadAuthority, BadBinding, BadKey];
    the_key_with_a_second_name: load(&maker(), |at| hard_link(at.join("app.key"), at.join("text")).unwrap()).unwrap_err() => BadKey;
    the_key_readable_for_others: load(&maker(), |at| set_permissions(at.join("app.key"), Permissions::from_mode(0o640)).unwrap()).unwrap_err() => BadKey;
    ca_pem_writable_for_others: load(&maker(), |at| set_permissions(at.join("ca.pem"), Permissions::from_mode(0o646)).unwrap()).unwrap_err() => BadAuthority;
    a_key_with_a_line_end: load(&maker(), |at| edit(at, "app.key", "-key", "\nkey")).unwrap_err() => BadKey;
    an_address_that_is_not_private: load(&maker(), |at| edit(at, "binding.json", "192.168.0.2", "192.0.2.1")).unwrap_err() => AddressNotPrivate;
    a_name_instead_of_an_address: load(&maker(), |at| edit(at, "binding.json", "192.168.0.2", "bridge.example.com")).unwrap_err() => BadBinding;
    a_port_that_is_not_there: load(&maker(), |at| edit(at, "binding.json", r#""port": 443,"#, "")).unwrap_err() => BadBinding;
    a_port_that_cannot_be: load(&maker(), |at| edit(at, "binding.json", "443", "0")).unwrap_err() => BadBinding;
    // This runs the next test once more. graviola has a switch for an old processor, but not in a release.
    an_old_processor: String::from_utf8_lossy(&Command::new(current_exe().unwrap()).args(["--exact", "tests::what_debug_prints"])
        .env("GRAVIOLA_CPU_DISABLE_aes", "1").output().unwrap().stdout).contains("OldProcessor") => cfg!(debug_assertions);
    what_debug_prints: format!("{:?}", load(&maker(), |_| {}).unwrap()) => "Bridge";
    the_four_questions: [Lights, Rooms, Devices, Connections].map(|it| load(&maker(), |_| {}).unwrap().request(it)) =>
        ["light", "room", "device", "zigbee_connectivity"].map(|name| format!("GET /clip/v2/resource/{name} HTTP/1.1\r\nHost: 192.168.0.2\r\n\
            hue-application-key: {KEY}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"));
    // The brackets keep these patterns from finding themselves. The first line shows that the search works.
    where_get_stands: ["src/lib.rs\n", ".rlib\n"].map(|end| find("G[E]T /clip").contains(end)) => [true, true];
    no_other_method: find("(P[O]ST|P[U]T|P[A]TCH|D[E]LETE|H[E]AD|O[P]TIONS|C[O]NNECT|T[R]ACE) /|\"(P[O]ST|P[U]T|P[A]TCH|D[E]LETE|H[E]AD|O[P]TIONS|C[O]NNECT|T[R]ACE)") => "";
    nothing_from_the_environment: find("K[e]yLogFile|env::v[a]r") => "";
    a_body_in_chunks: read(&format!("{HEAD}Transfer-Encoding: chunked\r\n\r\n1\r\n[\r\n1\r\n]\r\n0\r\n\r\n")) => Ok(b"[]".into());
    a_redirect: read(&GOOD.concat().replace("200 OK", "302 Found")) => Err(Redirect);
    a_status_401: read(&GOOD.concat().replace("200 OK", "401 Unauthorized")) => Err(OtherStatus);
    a_status_500: read(&GOOD.concat().replace("200 OK", "500 Internal Server Error")) => Err(OtherStatus);
    a_header_twice: read(&GOOD.concat().replace("Content-Length", "content-type: application/json\r\nContent-Length")) => Err(HeaderTwice);
    another_content_type: read(&GOOD.concat().replace("application/json", "text/html")) => Err(OtherContent);
    more_than_a_mebibyte_with_a_length: read(&GOOD.concat().replace(": 2", ": 1048577")) => Err(TooLong);
    more_than_a_mebibyte_in_chunks: read(&format!("{HEAD}Transfer-Encoding: chunked\r\n\r\n100000\r\n{}\r\n1\r\n", " ".repeat(0x100000))) => Err(TooLong);
    cut_off_with_a_length: read(&GOOD.concat().replace(": 2", ": 3")) => Err(CutOff);
    cut_off_in_chunks: read(&format!("{HEAD}Transfer-Encoding: chunked\r\n\r\n2\r\n[]\r\n")) => Err(CutOff);
    a_chunk_with_a_wrong_size: read(&format!("{HEAD}Transfer-Encoding: chunked\r\n\r\n1\r\n[]\r\n0\r\n\r\n")) => Err(BadAnswer);
    a_chunk_without_a_size: read(&format!("{HEAD}Transfer-Encoding: chunked\r\n\r\n2\r\n[]\r\n\r\n\r\n")) => Err(BadAnswer);
    not_json: read(&GOOD.concat().replace("[]", "[}")) => Err(BadAnswer);
    bytes_after_the_end: ask(|maker| chain(&[&sign(paper(NUMBER, BRIDGE), Some(maker))]), &[GOOD[0], GOOD[1], " "], 50) => Err(BadAnswer);
    a_bridge_that_does_not_hang_up: ask(|maker| chain(&[&sign(paper(NUMBER, BRIDGE), Some(maker))]), &[GOOD[0], GOOD[1], "", "", ""], 1500) => Ok(b"[]".into());
    one_byte_each_second: ask(|maker| chain(&[&sign(paper(NUMBER, BRIDGE), Some(maker))]), &HEAD.split("").collect::<Vec<_>>(), 1000) => Err(TooLate);
    nobody_takes_the_connection: {
        let (queue, mut bridge) = (TcpListener::bind("127.0.0.1:0").unwrap(), load(&maker(), |_| {}).unwrap());
        bridge.address = queue.local_addr().unwrap();
        let connect = || TcpStream::connect_timeout(&bridge.address, Duration::from_millis(200)).ok();
        let (_full, start) = (std::iter::from_fn(connect).collect::<Vec<_>>(), Instant::now());
        (bridge.ask(Lights), start.elapsed().as_secs())
    } => (Err(NoConnection), 10);
}
