//! Custom DNS for page loads.
//!
//! WebKit resolves host names in its network process with the system
//! resolver and has no API to replace it. When a custom resolver is chosen,
//! every browsing session is pointed at a SOCKS5 proxy that runs inside this
//! process on the loopback interface. GLib sends host names to SOCKS5 proxies
//! unresolved, so the proxy resolves them with Hickory DNS (plain DNS or DNS
//! over HTTPS) and then connects to the site directly.

use anyhow::{Context, Result, bail, ensure};
use gtk::{glib, prelude::*};
use hickory_resolver::{
    TokioResolver,
    config::{
        CLOUDFLARE, ConnectionConfig, GOOGLE, NameServerConfig, QUAD9, ResolverConfig, ServerGroup,
    },
    net::runtime::TokioRuntimeProvider,
};
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::watch,
};

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub enum Provider {
    #[default]
    System,
    Cloudflare,
    Google,
    Quad9,
    AdGuard,
    Custom,
}

impl Provider {
    pub const ALL: [Self; 6] = [
        Self::System,
        Self::Cloudflare,
        Self::Google,
        Self::Quad9,
        Self::AdGuard,
        Self::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Cloudflare => "Cloudflare",
            Self::Google => "Google",
            Self::Quad9 => "Quad9",
            Self::AdGuard => "AdGuard",
            Self::Custom => "Custom",
        }
    }

    fn group(self) -> Option<ServerGroup<'static>> {
        match self {
            Self::Cloudflare => Some(CLOUDFLARE),
            Self::Google => Some(GOOGLE),
            Self::Quad9 => Some(QUAD9),
            Self::AdGuard => Some(ADGUARD),
            Self::System | Self::Custom => None,
        }
    }
}

const ADGUARD: ServerGroup<'static> = ServerGroup {
    ips: &[
        IpAddr::V4(Ipv4Addr::new(94, 140, 14, 14)),
        IpAddr::V4(Ipv4Addr::new(94, 140, 15, 15)),
        IpAddr::V6(Ipv6Addr::new(0x2a10, 0x50c0, 0, 0, 0, 0, 0xad1, 0xff)),
        IpAddr::V6(Ipv6Addr::new(0x2a10, 0x50c0, 0, 0, 0, 0, 0xad2, 0xff)),
    ],
    server_name: "dns.adguard-dns.com",
    path: "/dns-query",
};

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct DnsSettings {
    pub provider: Provider,
    /// Use DNS over HTTPS instead of plain DNS.
    pub encrypted: bool,
    /// For `Provider::Custom`: comma-separated server addresses for plain
    /// DNS, or a `https://` endpoint for DNS over HTTPS.
    pub custom: String,
}

impl Default for DnsSettings {
    fn default() -> Self {
        Self {
            provider: Provider::System,
            encrypted: true,
            custom: String::new(),
        }
    }
}

/// A parsed custom DNS over HTTPS endpoint.
struct Endpoint {
    host: String,
    port: u16,
    path: String,
}

fn endpoint(input: &str) -> Result<Endpoint> {
    let url = url::Url::parse(input.trim())
        .context("Enter a DNS over HTTPS address such as https://dns.example/dns-query.")?;
    ensure!(
        url.scheme() == "https",
        "DNS over HTTPS addresses start with https://."
    );
    let host = match url.host() {
        Some(url::Host::Domain(name)) => name.to_owned(),
        Some(url::Host::Ipv4(ip)) => ip.to_string(),
        Some(url::Host::Ipv6(ip)) => ip.to_string(),
        None => bail!("The DNS over HTTPS address needs a host."),
    };
    Ok(Endpoint {
        host,
        port: url.port().unwrap_or(443),
        path: url.path().to_owned(),
    })
}

fn plain_servers(input: &str) -> Result<Vec<SocketAddr>> {
    let servers = input
        .split([',', ' ', '\n'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            part.parse::<SocketAddr>()
                .or_else(|_| part.parse::<IpAddr>().map(|ip| SocketAddr::new(ip, 53)))
                .with_context(|| format!("\"{part}\" is not an IP address."))
        })
        .collect::<Result<Vec<_>>>()?;
    ensure!(
        !servers.is_empty(),
        "Enter at least one DNS server address."
    );
    Ok(servers)
}

impl DnsSettings {
    /// Checks the settings without any network access.
    pub fn validate(&self) -> Result<()> {
        if self.provider == Provider::Custom {
            if self.encrypted {
                endpoint(&self.custom)?;
            } else {
                plain_servers(&self.custom)?;
            }
        }
        Ok(())
    }

    /// Builds the resolver configuration. For a custom DNS over HTTPS server
    /// named by host, this looks up its address once with the system resolver.
    fn resolver_config(&self) -> Result<Option<ResolverConfig>> {
        if let Some(group) = self.provider.group() {
            return Ok(Some(if self.encrypted {
                ResolverConfig::https(&group)
            } else {
                ResolverConfig::udp_and_tcp(&group)
            }));
        }
        if self.provider == Provider::System {
            return Ok(None);
        }
        let servers = if self.encrypted {
            let endpoint = endpoint(&self.custom)?;
            let addresses: Vec<IpAddr> = match endpoint.host.parse::<IpAddr>() {
                Ok(ip) => vec![ip],
                Err(_) => (endpoint.host.as_str(), endpoint.port)
                    .to_socket_addrs()
                    .with_context(|| format!("Could not find {}", endpoint.host))?
                    .map(|address| address.ip())
                    .collect(),
            };
            let name: Arc<str> = Arc::from(endpoint.host.as_str());
            let path: Arc<str> = Arc::from(endpoint.path.as_str());
            addresses
                .into_iter()
                .map(|ip| {
                    let mut connection = ConnectionConfig::https(name.clone(), Some(path.clone()));
                    connection.port = endpoint.port;
                    NameServerConfig::new(ip, true, vec![connection])
                })
                .collect()
        } else {
            plain_servers(&self.custom)?
                .into_iter()
                .map(|address| {
                    let mut udp = ConnectionConfig::udp();
                    udp.port = address.port();
                    let mut tcp = ConnectionConfig::tcp();
                    tcp.port = address.port();
                    NameServerConfig::new(address.ip(), true, vec![udp, tcp])
                })
                .collect()
        };
        Ok(Some(ResolverConfig::from_name_servers(servers)))
    }
}

type Slot = Option<Arc<TokioResolver>>;

struct Proxy {
    runtime: tokio::runtime::Runtime,
    port: u16,
    user: String,
    password: String,
    resolver: watch::Sender<Slot>,
    generation: AtomicU64,
}

impl Proxy {
    fn uri(&self) -> String {
        format!(
            "socks5://{}:{}@127.0.0.1:{}",
            self.user, self.password, self.port
        )
    }
}

fn secret() -> Result<String> {
    let mut bytes = [0u8; 16];
    std::io::Read::read_exact(&mut std::fs::File::open("/dev/urandom")?, &mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn proxy() -> Result<&'static Proxy> {
    static PROXY: OnceLock<Proxy> = OnceLock::new();
    if let Some(proxy) = PROXY.get() {
        return Ok(proxy);
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("nothing-dns")
        .enable_all()
        .build()?;
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let (resolver, _) = watch::channel(None);
    let proxy = Proxy {
        port,
        user: secret()?,
        password: secret()?,
        resolver,
        generation: AtomicU64::new(0),
        runtime,
    };
    let credentials = Arc::new((proxy.user.clone(), proxy.password.clone()));
    let slots = proxy.resolver.clone();
    proxy.runtime.spawn(async move {
        let listener = match TcpListener::from_std(listener) {
            Ok(listener) => listener,
            Err(error) => {
                eprintln!("DNS proxy: {error}");
                return;
            }
        };
        let slots_left = Arc::new(tokio::sync::Semaphore::new(MAX_CONNECTIONS));
        loop {
            let Ok((client, _)) = listener.accept().await else {
                continue;
            };
            // Past the limit, new connections are closed at once.
            let Ok(permit) = slots_left.clone().try_acquire_owned() else {
                continue;
            };
            let credentials = credentials.clone();
            let resolver = slots.subscribe();
            tokio::spawn(async move {
                let _ = serve(client, &credentials, resolver).await;
                drop(permit);
            });
        }
    });
    Ok(PROXY.get_or_init(|| proxy))
}

async fn reply(client: &mut TcpStream, code: u8) -> std::io::Result<()> {
    client.write_all(&[5, code, 0, 1, 0, 0, 0, 0, 0, 0]).await
}

fn same(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .fold(0u8, |difference, (a, b)| difference | (a ^ b))
            == 0
}

async fn read_bytes(client: &mut TcpStream, length: usize) -> std::io::Result<Vec<u8>> {
    let mut bytes = vec![0; length];
    client.read_exact(&mut bytes).await?;
    Ok(bytes)
}

/// Resolver options for browsing. The defaults ask two servers at a time
/// and wait 5 s for each; a provider's presets include IPv6 servers, so on a
/// network without working IPv6 a lookup could wait for those to time out
/// before trying the IPv4 ones. All servers are asked at once and the first
/// answer wins, a slow server is given up on after 2 s, and answers are
/// cached longer and in greater number than the 32 the defaults keep, so a
/// page's dozens of hosts are not looked up again on every connection.
fn tune(options: &mut hickory_resolver::config::ResolverOpts) {
    options.num_concurrent_reqs = 8;
    options.timeout = Duration::from_secs(2);
    options.attempts = 2;
    options.cache_size = 4096;
    options.positive_min_ttl = Some(Duration::from_secs(60));
}

/// Set NOTHING_NET_LOG=1 to print how long each lookup and connection takes.
fn net_log() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("NOTHING_NET_LOG").is_some())
}

async fn lookup(resolver: watch::Receiver<Slot>, name: &str) -> Result<Vec<IpAddr>> {
    let started = std::time::Instant::now();
    let result = resolve(resolver, name).await;
    if net_log() {
        match &result {
            Ok(addresses) => eprintln!(
                "[net] lookup {name}: {} ms, {addresses:?}",
                started.elapsed().as_millis()
            ),
            Err(error) => eprintln!(
                "[net] lookup {name}: failed after {} ms: {error:#}",
                started.elapsed().as_millis()
            ),
        }
    }
    result
}

async fn resolve(mut resolver: watch::Receiver<Slot>, name: &str) -> Result<Vec<IpAddr>> {
    let ready = tokio::time::timeout(
        Duration::from_secs(10),
        resolver.wait_for(|slot| slot.is_some()),
    )
    .await
    .context("DNS resolver is not ready")??
    .clone()
    .expect("ready resolver");
    let answer = ready.lookup_ip(name).await?;
    Ok(answer.iter().collect())
}

/// Most proxy connections open at once. WebKit keeps far fewer than this.
const MAX_CONNECTIONS: usize = 512;
/// Time a client has to finish the SOCKS handshake, including the DNS
/// lookup and connecting to the site.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(20);

/// Addresses a public host name must not resolve to. Refusing them stops DNS
/// rebinding: a page on a public name whose DNS later points it at this
/// computer or the local network. Local names (`localhost`, `*.local`) and
/// private IP addresses typed directly do not go through this check.
fn is_internal(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.octets()[0] == 0
                || (v4.octets()[0] == 100 && (v4.octets()[1] & 0xc0) == 64)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_internal(IpAddr::V4(v4));
            }
            let first = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80
        }
    }
}

async fn serve(
    mut client: TcpStream,
    credentials: &(String, String),
    resolver: watch::Receiver<Slot>,
) -> Result<()> {
    client.set_nodelay(true)?;
    let mut upstream = tokio::time::timeout(
        HANDSHAKE_TIMEOUT,
        handshake(&mut client, credentials, resolver),
    )
    .await
    .context("SOCKS handshake timed out")??;
    tokio::io::copy_bidirectional(&mut client, &mut upstream).await?;
    Ok(())
}

/// Authenticates the client, resolves and connects to the requested site,
/// and returns the connection to it.
async fn handshake(
    client: &mut TcpStream,
    credentials: &(String, String),
    resolver: watch::Receiver<Slot>,
) -> Result<TcpStream> {
    let mut head = [0u8; 2];
    client.read_exact(&mut head).await?;
    ensure!(head[0] == 5, "not SOCKS5");
    let methods = read_bytes(client, head[1].into()).await?;
    if !methods.contains(&2) {
        client.write_all(&[5, 0xff]).await?;
        bail!("client does not offer password authentication");
    }
    client.write_all(&[5, 2]).await?;
    let mut version = [0u8; 2];
    client.read_exact(&mut version).await?;
    ensure!(version[0] == 1, "bad authentication version");
    let user = read_bytes(client, version[1].into()).await?;
    let mut length = [0u8; 1];
    client.read_exact(&mut length).await?;
    let password = read_bytes(client, length[0].into()).await?;
    let allowed = same(&user, credentials.0.as_bytes()) & same(&password, credentials.1.as_bytes());
    client.write_all(&[1, if allowed { 0 } else { 1 }]).await?;
    ensure!(allowed, "wrong proxy credentials");

    let mut request = [0u8; 4];
    client.read_exact(&mut request).await?;
    ensure!(request[0] == 5, "not SOCKS5");
    if request[1] != 1 {
        reply(client, 7).await?;
        bail!("only CONNECT is supported");
    }
    let addresses = match request[3] {
        1 => {
            let bytes = read_bytes(client, 4).await?;
            vec![IpAddr::from(<[u8; 4]>::try_from(bytes.as_slice())?)]
        }
        4 => {
            let bytes = read_bytes(client, 16).await?;
            vec![IpAddr::from(<[u8; 16]>::try_from(bytes.as_slice())?)]
        }
        3 => {
            let mut length = [0u8; 1];
            client.read_exact(&mut length).await?;
            let name = String::from_utf8(read_bytes(client, length[0].into()).await?)?;
            let name = name.trim_start_matches('[').trim_end_matches(']');
            if let Ok(ip) = name.parse::<IpAddr>() {
                vec![ip]
            } else if name == "localhost" || name.ends_with(".localhost") {
                vec![
                    IpAddr::V4(Ipv4Addr::LOCALHOST),
                    IpAddr::V6(Ipv6Addr::LOCALHOST),
                ]
            } else {
                match lookup(resolver, name).await {
                    Ok(addresses) if addresses.iter().any(|ip| is_internal(*ip)) => {
                        eprintln!("Refusing {name}: it resolves to a local or private address");
                        reply(client, 2).await?;
                        bail!("{name} resolves to an internal address");
                    }
                    Ok(addresses) if !addresses.is_empty() => addresses,
                    result => {
                        if let Err(error) = result {
                            eprintln!("DNS lookup for {name} failed: {error:#}");
                        }
                        reply(client, 4).await?;
                        bail!("could not resolve {name}");
                    }
                }
            }
        }
        _ => {
            reply(client, 8).await?;
            bail!("unsupported address type");
        }
    };
    let mut port = [0u8; 2];
    client.read_exact(&mut port).await?;
    let port = u16::from_be_bytes(port);
    let started = std::time::Instant::now();
    let connected = connect_fastest(addresses, port).await;
    if net_log() {
        match &connected {
            Some(stream) => eprintln!(
                "[net] connect {:?}: {} ms",
                stream.peer_addr().ok(),
                started.elapsed().as_millis()
            ),
            None => eprintln!(
                "[net] connect to port {port}: failed after {} ms",
                started.elapsed().as_millis()
            ),
        }
    }
    let Some(upstream) = connected else {
        reply(client, 5).await?;
        bail!("could not connect");
    };
    upstream.set_nodelay(true)?;
    reply(client, 0).await?;
    Ok(upstream)
}

/// Hosts that WebKit reaches without the proxy.
const DIRECT: [&str; 11] = [
    "localhost",
    "*.localhost",
    "*.local",
    "127.0.0.0/8",
    "::1",
    "10.0.0.0/8",
    "172.16.0.0/12",
    "192.168.0.0/16",
    "169.254.0.0/16",
    "fc00::/7",
    "fe80::/10",
];

thread_local! {
    static SESSIONS: RefCell<Vec<glib::WeakRef<webkit6::NetworkSession>>> = const { RefCell::new(Vec::new()) };
    static PROXY_URI: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn apply(session: &webkit6::NetworkSession, uri: Option<&str>) {
    match uri {
        Some(uri) => {
            let settings = webkit6::NetworkProxySettings::new(Some(uri), &DIRECT);
            session.set_proxy_settings(webkit6::NetworkProxyMode::Custom, Some(&settings));
        }
        None => session.set_proxy_settings(webkit6::NetworkProxyMode::Default, None),
    }
}

/// Routes a network session through the configured resolver, now and after
/// later changes in Settings.
pub fn register(session: &webkit6::NetworkSession) {
    PROXY_URI.with(|uri| apply(session, uri.borrow().as_deref()));
    SESSIONS.with(|sessions| {
        let mut sessions = sessions.borrow_mut();
        sessions.retain(|session| session.upgrade().is_some());
        sessions.push(session.downgrade());
    });
}

/// Applies DNS settings to every registered session.
pub fn configure(settings: &DnsSettings) {
    let uri = if settings.provider == Provider::System {
        None
    } else {
        match start(settings.clone()) {
            Ok(uri) => Some(uri),
            Err(error) => {
                eprintln!("Custom DNS unavailable ({error:#}); using the system resolver");
                None
            }
        }
    };
    PROXY_URI.with(|current| current.replace(uri.clone()));
    SESSIONS.with(|sessions| {
        for session in sessions
            .borrow()
            .iter()
            .filter_map(|session| session.upgrade())
        {
            apply(&session, uri.as_deref());
        }
    });
}

/// Delay before trying the next address while earlier attempts are pending.
const STAGGER: Duration = Duration::from_millis(250);
/// Longest a single connection attempt may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);

/// Connects to the first address that answers, after RFC 8305 (Happy
/// Eyeballs): IPv6 and IPv4 addresses take turns, a new attempt starts
/// every 250 ms or as soon as one fails, and the first connection wins.
/// Trying the addresses one by one, each with a 10 s timeout, made every
/// site on a network with broken IPv6 wait 10 s per IPv6 address, and
/// WebKit often gave up first, so pages loaded slowly or not at first try.
async fn connect_fastest(addresses: Vec<IpAddr>, port: u16) -> Option<TcpStream> {
    let first_v6 = addresses.first().is_some_and(IpAddr::is_ipv6);
    let (v6, v4): (Vec<IpAddr>, Vec<IpAddr>) = addresses.into_iter().partition(IpAddr::is_ipv6);
    let (mut first, mut second) = if first_v6 {
        (v6.into_iter(), v4.into_iter())
    } else {
        (v4.into_iter(), v6.into_iter())
    };
    let mut ordered = Vec::new();
    loop {
        match (first.next(), second.next()) {
            (None, None) => break,
            (a, b) => ordered.extend(a.into_iter().chain(b)),
        }
    }
    let mut pending = ordered.into_iter().map(|ip| SocketAddr::new(ip, port));
    let mut attempts = tokio::task::JoinSet::new();
    loop {
        let started = match pending.next() {
            Some(address) => {
                attempts.spawn(tokio::time::timeout(
                    CONNECT_TIMEOUT,
                    TcpStream::connect(address),
                ));
                true
            }
            None => false,
        };
        if attempts.is_empty() {
            return None;
        }
        let finished = if started {
            match tokio::time::timeout(STAGGER, attempts.join_next()).await {
                Ok(finished) => finished,
                Err(_) => continue,
            }
        } else {
            attempts.join_next().await
        };
        if let Some(Ok(Ok(Ok(stream)))) = finished {
            return Some(stream);
        }
    }
}

fn start(settings: DnsSettings) -> Result<String> {
    settings.validate()?;
    let proxy = proxy()?;
    let generation = proxy.generation.fetch_add(1, Ordering::SeqCst) + 1;
    proxy.resolver.send_replace(None);
    proxy.runtime.spawn(async move {
        let built = tokio::task::spawn_blocking(move || settings.resolver_config()).await;
        let resolver = match built {
            Ok(Ok(Some(config))) => {
                let mut builder =
                    TokioResolver::builder_with_config(config, TokioRuntimeProvider::default());
                tune(builder.options_mut());
                builder.build().map_err(anyhow::Error::from)
            }
            Ok(Ok(None)) => return,
            Ok(Err(error)) => Err(error),
            Err(error) => Err(error.into()),
        };
        match resolver {
            Ok(resolver) if proxy.generation.load(Ordering::SeqCst) == generation => {
                proxy.resolver.send_replace(Some(Arc::new(resolver)));
            }
            Ok(_) => (),
            Err(error) => eprintln!("Could not start the DNS resolver: {error:#}"),
        }
    });
    Ok(proxy.uri())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_custom_servers() {
        let mut settings = DnsSettings {
            provider: Provider::Custom,
            encrypted: false,
            custom: "1.1.1.1, [2606:4700:4700::1111]:53".into(),
        };
        assert!(settings.validate().is_ok());
        settings.custom = "dns.example".into();
        assert!(settings.validate().is_err());
        settings.encrypted = true;
        settings.custom = "https://dns.example/dns-query".into();
        assert!(settings.validate().is_ok());
        settings.custom = "http://dns.example/dns-query".into();
        assert!(settings.validate().is_err());
    }

    #[test]
    fn presets_need_no_network() {
        for provider in Provider::ALL {
            let settings = DnsSettings {
                provider,
                ..Default::default()
            };
            if provider != Provider::Custom {
                assert_eq!(
                    settings.resolver_config().unwrap().is_some(),
                    provider != Provider::System
                );
            }
        }
    }

    #[test]
    fn proxy_resolves_through_socks() {
        let proxy = proxy().unwrap();
        let mut config = ResolverConfig::from_name_servers(vec![]);
        config.name_servers.clear();
        let resolver = proxy.runtime.block_on(async {
            TokioResolver::builder_with_config(config, TokioRuntimeProvider::default())
                .build()
                .unwrap()
        });
        proxy.resolver.send_replace(Some(Arc::new(resolver)));
        proxy.runtime.block_on(async {
            let target = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
            let port = target.local_addr().unwrap().port();
            tokio::spawn(async move {
                let (mut stream, _) = target.accept().await.unwrap();
                stream.write_all(b"pong").await.unwrap();
            });
            let mut client = TcpStream::connect((Ipv4Addr::LOCALHOST, proxy.port))
                .await
                .unwrap();
            client.write_all(&[5, 1, 2]).await.unwrap();
            let mut answer = [0u8; 2];
            client.read_exact(&mut answer).await.unwrap();
            assert_eq!(answer, [5, 2]);
            let mut auth = vec![1, proxy.user.len() as u8];
            auth.extend(proxy.user.as_bytes());
            auth.push(proxy.password.len() as u8);
            auth.extend(proxy.password.as_bytes());
            client.write_all(&auth).await.unwrap();
            client.read_exact(&mut answer).await.unwrap();
            assert_eq!(answer, [1, 0]);
            let mut request = vec![5, 1, 0, 3, 9];
            request.extend(b"localhost");
            request.extend(port.to_be_bytes());
            client.write_all(&request).await.unwrap();
            let mut response = [0u8; 10];
            client.read_exact(&mut response).await.unwrap();
            assert_eq!(response[1], 0);
            let mut pong = [0u8; 4];
            client.read_exact(&mut pong).await.unwrap();
            assert_eq!(&pong, b"pong");
        });
    }
}
