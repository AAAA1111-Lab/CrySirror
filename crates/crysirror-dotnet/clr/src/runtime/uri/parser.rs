use super::codec;#[derive(Clone, Debug)]
pub(super) struct Parsed {
    pub original: Vec<u16>,
    pub absolute: bool,
    pub scheme: String,
    pub user: String,
    pub host: String,
    pub dns: String,
    pub idn: String,
    pub port: i32,
    pub path: String,
    pub query: String,
    pub fragment: String,
    pub kind: i32,
    pub authority: bool,
    pub mailto: bool,
    pub implicit_file: bool,
    pub dos: bool,
    pub unc: bool,
    pub well_formed: bool,
    pub user_escaped: bool,
    pub dangerous: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failure { Format, Kind, Provider, }

fn well_formed(text: &str, absolute: bool) -> bool {
    if absolute {
        let displayed = codec::unescape(text, true);
        // Fixed .NET8 IRI validation operates on the canonical IRI text once
        // Unicode or escaped unreserved text has triggered IRI normalization.
        let iri =
            text.chars().any(|c| !c.is_ascii()) ||
                    displayed.chars().any(|c| !c.is_ascii()) ||
                codec::unescape_unreserved(text) != text;
        if displayed.chars().any(|c| c as u32 > 0xffff) ||
                iri && displayed.contains(' ') {
            return false;
        }
    }
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'%' {
            if i + 2 >= b.len() || codec::hex(b[i + 1]).is_none() ||
                    codec::hex(b[i + 2]).is_none() {
                return false;
            }
            i += 3;
            continue;
        }
        if c <= 32 ||
                matches!(c,b'\\'|b'<'|b'>'|b'"'|b'{'|b'}'|b'|'|b'^'|b'\x60') {
            return false;
        }
        if !absolute && c == b'#' { return false; }
        i += 1;
    }
    true
}
fn parse_authority(input: &str, port_default: i32, file: bool)
    -> Result<(String, String, String, String, i32, i32), Failure> {
    let (user, endpoint) =
        input.rsplit_once('@').map(|(u, h)|
                    (codec::escape(u, 4, true),
                        h)).unwrap_or((String::new(), input));
    if file && !user.is_empty() { return Err(Failure::Format); }
    let (host, port_part) =
        if endpoint.starts_with('[') {
            let close = endpoint.find(']').ok_or(Failure::Format)?;
            let tail = &endpoint[close + 1..];
            if !tail.is_empty() && !tail.starts_with(':') {
                return Err(Failure::Format);
            }
            (&endpoint[..=close], tail.strip_prefix(':'))
        } else if let Some((h, p)) = endpoint.rsplit_once(':') {
            if h.contains(':') { return Err(Failure::Format); }
            (h, Some(p))
        } else { (endpoint, None) };
    let port =
        if let Some(p) = port_part {
            if file && !p.is_empty() { return Err(Failure::Format); }
            if p.is_empty() {
                port_default
            } else if !p.bytes().all(|c| c.is_ascii_digit()) {
                return Err(Failure::Format);
            } else {
                p.parse::<u32>().ok().filter(|v|
                                    *v <= 65535).ok_or(Failure::Format)? as i32
            }
        } else { port_default };
    if host.is_empty() {
        return Ok((user, String::new(), String::new(), String::new(), port,
                    1));
    }
    if let Some((ip, scope)) = codec::ipv6(host) {
        if !host.starts_with('[') { return Err(Failure::Format); }
        let ip = ip.to_string();
        let dns = format!("{ip}{scope}");
        return Ok((user, format!("[{ip}]"), dns.clone(), dns, port, 4));
    }
    if host.contains(['[', ']', '%']) { return Err(Failure::Format); }
    if let Some(ip) = codec::ipv4(host) {
        let h = ip.to_string();
        return Ok((user, h.clone(), h.clone(), h, port, 3));
    }
    let mut host = super::idn::canonical_host(host)?;
    if codec::host_kind(&host) != 2 { return Err(Failure::Format); }
    if host == "loopback" { host = "localhost".into(); }
    if file && host == "localhost" {
        return Ok((user, String::new(), String::new(), String::new(), port,
                    1));
    }
    let idn = if host.is_ascii() { host.clone() } else { String::new() };
    Ok((user, host.clone(), host, idn, port, 2))
}
impl Parsed {
    pub fn relative(original: Vec<u16>) -> Self {
        let text = String::from_utf16_lossy(&original);
        let good = well_formed(&text, false);
        Self {
            original,
            absolute: false,
            scheme: String::new(),
            user: String::new(),
            host: String::new(),
            dns: String::new(),
            idn: String::new(),
            port: -1,
            path: String::new(),
            query: String::new(),
            fragment: String::new(),
            kind: 0,
            authority: false,
            mailto: false,
            implicit_file: false,
            dos: false,
            unc: false,
            well_formed: good,
            user_escaped: false,
            dangerous: false,
        }
    }
    pub fn parse(input: &[u16], kind: i32, dangerous: bool,
        user_escaped: bool) -> Result<Self, Failure> {
        if !(0..=2).contains(&kind) { return Err(Failure::Kind); }
        if input.len() > 65519 { return Err(Failure::Format); }
        let raw = String::from_utf16_lossy(input);
        let trimmed = raw.trim_matches(|c: char| c.is_ascii_whitespace());
        let drive =
            trimmed.as_bytes().get(1).is_some_and(|c|
                        *c == b':' || *c == b'|') &&
                trimmed.as_bytes().first().is_some_and(u8::is_ascii_alphabetic);
        if drive &&
                !trimmed.as_bytes().get(2).is_some_and(|c|
                            matches!(c,b'/'|b'\\')) {
            return Err(Failure::Format);
        }
        let implicit_unc = trimmed.starts_with("\\\\");
        let implicit_unix =
            kind == 1 && trimmed.starts_with('/') &&
                !trimmed.starts_with("//");
        let colon =
            trimmed.find(':').filter(|i| codec::scheme(&trimmed[..*i]));
        let absolute =
            drive || implicit_unc || implicit_unix || colon.is_some();
        if !absolute {
            if kind == 1 { return Err(Failure::Format); }
            return Ok(Self::relative(input.to_vec()));
        }
        if kind == 2 { return Err(Failure::Format); }
        if trimmed.is_empty() { return Err(Failure::Format); }
        let implicit = drive || implicit_unc || implicit_unix;
        let (scheme, rest) =
            if implicit {
                ("file".to_string(), trimmed)
            } else {
                let i = colon.unwrap();
                (trimmed[..i].to_ascii_lowercase(), &trimmed[i + 1..])
            };
        let file = scheme == "file";
        let mailto = scheme == "mailto";
        let requires_authority =
            matches!(scheme.as_str(),"http"|"https"|"ws"|"wss"|"ftp"|"gopher"|"nntp"|"net.tcp");
        let mut rest = rest.to_string();
        if implicit && drive {
            rest = format!("/{}",rest.replacen('|',":",1).replace('\\',"/"));
        }
        if implicit_unc { rest = rest.replace('\\', "/"); }
        let authority = file || mailto || rest.starts_with("//");
        if requires_authority && !rest.starts_with("//") {
            return Err(Failure::Format);
        }
        if authority { rest = rest.replace('\\', "/"); }
        let mut user = String::new();
        let mut host = String::new();
        let mut dns = String::new();
        let mut idn = String::new();
        let mut port = codec::default_port(&scheme);
        let mut host_kind = if authority { 1 } else { 0 };
        let mut path_rest = rest.as_str();
        if rest.starts_with("//") || mailto {
            let endpoint = if mailto { rest.as_str() } else { &rest[2..] };
            let end =
                endpoint.find(['/', '?', '#']).unwrap_or(endpoint.len());
            (user, host, dns, idn, port, host_kind) =
                parse_authority(&endpoint[..end], port, file)?;
            path_rest = &endpoint[end..];
            if requires_authority && host.is_empty() {
                return Err(Failure::Format);
            }
        }
        let (before_fragment, fragment_raw) =
            if dangerous {
                (path_rest, None)
            } else {
                path_rest.split_once('#').map(|(a, b)|
                            (a, Some(b))).unwrap_or((path_rest, None))
            };
        let (path_raw, query_raw) =
            before_fragment.split_once('?').map(|(a, b)|
                        (a, Some(b))).unwrap_or((before_fragment, None));
        let mut path =
            if dangerous {
                path_raw.to_string()
            } else if user_escaped {
                codec::unescape_unreserved(path_raw)
            } else { codec::escape(path_raw, 2, !implicit) };
        if !dangerous && authority {
            if file {
                path =
                    path.replace("%2F",
                                    "/").replace("%2f",
                                "/").replace("%5C", "/").replace("%5c", "/");
            }
            path = codec::clean_path(&path);
        }
        if authority && !mailto && path.is_empty() { path = "/".into(); }
        if file && !path.starts_with('/') { path.insert(0, '/'); }
        let dos =
            file && path.as_bytes().get(2) == Some(&b':') &&
                path.as_bytes().get(1).is_some_and(u8::is_ascii_alphabetic);
        let query =
            query_raw.map(|q|
                        format!("?{}",if dangerous{q.to_string()}else if
                            user_escaped{codec::unescape_unreserved(q)}else{codec::escape(q,3,true)})).unwrap_or_default();
        let fragment =
            fragment_raw.map(|q|
                        format!("#{}",if
                            user_escaped{codec::unescape_unreserved(q)}else{codec::escape(q,3,true)})).unwrap_or_default();
        let valid =
            !implicit &&
                if dangerous {
                    well_formed(&trimmed[..trimmed.len().saturating_sub(path_rest.len())],
                        true)
                } else {
                    well_formed(trimmed, true) &&
                        !fragment_raw.is_some_and(|s| s.contains('#'))
                };
        Ok(Self {
                original: input.to_vec(),
                absolute: true,
                scheme,
                user,
                host: host.clone(),
                dns,
                idn,
                port,
                path,
                query,
                fragment,
                kind: host_kind,
                authority,
                mailto,
                implicit_file: implicit,
                dos,
                unc: file && !host.is_empty(),
                well_formed: valid,
                user_escaped,
                dangerous,
            })
    }
    pub fn is_default_port(&self) -> bool {
        self.port == codec::default_port(&self.scheme)
    }
    pub fn idn_host(&self) -> Result<String, Failure> {
        if self.idn.is_empty() && !self.host.is_empty() {
            super::idn::ascii(&self.host)
        } else { Ok(self.idn.clone()) }
    }
    pub fn prefix(&self, include_user: bool, strong_port: bool) -> String {
        let mut s =
            format!("{}:{}",self.scheme,if
                self.authority&&!self.mailto{"//"}else{""});
        if include_user && !self.user.is_empty() {
            s.push_str(&self.user);
            s.push('@');
        }
        s.push_str(&self.host);
        if self.port >= 0 && (strong_port || !self.is_default_port()) {
            s.push(':');
            s.push_str(&self.port.to_string());
        }
        s
    }
    pub fn full(&self, format: i32) -> String {
        if !self.absolute { return String::from_utf16_lossy(&self.original); }
        let s =
            format!("{}{}{}{}",self.prefix(true,false),self.path,self.query,self.fragment);
        match format {
            2 => codec::unescape(&s, false),
            3 => codec::unescape(&s, true),
            _ => s,
        }
    }
    pub fn authority_text(&self) -> String {
        let mut host = self.host.clone();
        if self.port >= 0 && !self.is_default_port() {
            host.push(':');
            host.push_str(&self.port.to_string());
        }
        host
    }
    pub fn absolute_path(&self) -> String {
        if self.dos { self.path[1..].to_string() } else { self.path.clone() }
    }
    pub fn local_path(&self) -> String {
        let text = codec::unescape(&self.path, false);
        if self.unc {
            format!("\\\\{}{}",self.host,text.replace('/',"\\"))
        } else if self.dos { text[1..].replace('/', "\\") } else { text }
    }
    pub fn loopback(&self) -> bool {
        self.scheme == "file" && self.host.is_empty() ||
                    matches!(self.host.as_str(),"localhost"|"loopback") ||
                codec::ipv4(&self.host).is_some_and(|a| a.is_loopback()) ||
            codec::ipv6(&self.host).is_some_and(|(a, _)|
                    a.is_loopback() ||
                        a.to_ipv4_mapped().is_some_and(|x| x.is_loopback()))
    }
    pub fn segments(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut start = 0;
        for (i, c) in self.path.char_indices() {
            if c == '/' {
                out.push(self.path[start..=i].to_string());
                start = i + 1;
            }
        }
        if start < self.path.len() {
            out.push(self.path[start..].to_string());
        }
        out
    }
    pub fn same_origin(&self, other: &Self) -> bool {
        self.absolute && other.absolute && self.scheme == other.scheme &&
                self.host == other.host && self.port == other.port
    }
    pub fn resolve(base: &Self, input: &[u16], user_escaped: bool)
        -> Result<Self, Failure> {
        let text = String::from_utf16_lossy(input);
        let text = text.trim_matches(|c: char| c.is_ascii_whitespace());
        match Self::parse(&text.encode_utf16().collect::<Vec<_>>(), 0, false,
                user_escaped) {
            Ok(parsed) if parsed.absolute => return Ok(parsed),
            Err(Failure::Provider) => return Err(Failure::Provider),
            _ => (),
        }
        let full =
            if text.is_empty() {
                base.full(1)
            } else if text.starts_with("//") {
                format!("{}:{text}",base.scheme)
            } else if text.starts_with('#') {
                format!("{}{}{}{text}",base.prefix(true,false),base.path,base.query)
            } else if text.starts_with('?') {
                format!("{}{}{text}",base.prefix(true,false),base.path)
            } else if text.starts_with('/') || text.starts_with('\\') {
                format!("{}{text}",base.prefix(true,false))
            } else {
                let last = base.path.rfind('/').map(|n| n + 1).unwrap_or(0);
                let path = format!("{}{text}",&base.path[..last]);
                let end = path.find(['?', '#']).unwrap_or(path.len());
                format!("{}{}{}",base.prefix(true,false),codec::clean_path(&path[..end]),&path[end..])
            };
        Self::parse(&full.encode_utf16().collect::<Vec<_>>(), 1, false,
            user_escaped)
    }
    pub fn relative_to(&self, target: &Self) -> Self {
        if !self.same_origin(target) { return target.clone(); }
        let path =
            if self.path == target.path {
                String::new()
            } else {
                let base_dir =
                    self.path.rfind('/').map(|i|
                                &self.path[..i + 1]).unwrap_or("");
                let a: Vec<_> = base_dir.split('/').collect();
                let b: Vec<_> = target.path.split('/').collect();
                let mut n = 0;
                while n + 1 < a.len() && n < b.len() && a[n] == b[n] {
                    n += 1;
                }
                let mut out = "../".repeat(a.len().saturating_sub(n + 1));
                out.push_str(&b[n..].join("/"));
                if out.split('/').next().is_some_and(|s| s.contains(':')) {
                    out = format!("./{out}");
                }
                out
            };
        Self::relative(format!("{path}{}{}",target.query,target.fragment).encode_utf16().collect())
    }
    pub fn is_base_of(&self, target: &Self) -> bool {
        if !self.same_origin(target) { return false; }
        let dir =
            self.path.rfind('/').map(|i| &self.path[..i + 1]).unwrap_or("");
        if self.scheme == "file" {
            target.path.to_ascii_lowercase().starts_with(&dir.to_ascii_lowercase())
        } else { target.path.starts_with(dir) }
    }
    pub fn components(&self, bits: u32, format: i32)
        -> Result<String, Failure> {
        if bits == 0x8000_0000 {
            if self.absolute { return Ok(self.full(format)); }
            let s =
                codec::escape(&String::from_utf16_lossy(&self.original), 1,
                    true);
            return Ok(match format {
                        2 => codec::unescape(&s, false),
                        3 => codec::unescape(&s, true),
                        _ => s,
                    });
        }
        if bits & 0x8000_0000 != 0 { return Err(Failure::Kind); }
        let keep = bits & 0x4000_0000 != 0;
        let bits = bits & 0x1ff;
        let mut out = String::new();
        let many = bits.count_ones() > 1;
        if bits & 1 != 0 {
            out.push_str(&self.scheme);
            if many || keep {
                out.push_str(if self.authority && !self.mailto {
                        "://"
                    } else { ":" });
            }
        }
        if bits & 2 != 0 {
            out.push_str(&self.user);
            if !self.user.is_empty() && (many || keep) { out.push('@'); }
        }
        if bits & 256 != 0 && self.kind == 2 {
            out.push_str(&super::idn::unicode(&self.host)?);
        } else if bits & (4 | 256) != 0 { out.push_str(&self.host); }
        if bits & (8 | 128) != 0 && self.port >= 0 &&
                (bits & 128 != 0 || !self.is_default_port()) {
            if many || keep { out.push(':'); }
            out.push_str(&self.port.to_string());
        }
        if bits & 16 != 0 {
            let path =
                if !keep && !many {
                    self.path.strip_prefix('/').unwrap_or(&self.path)
                } else { &self.path };
            out.push_str(path);
        }
        if bits & 32 != 0 {
            out.push_str(if !keep && !many {
                    self.query.strip_prefix('?').unwrap_or(&self.query)
                } else { &self.query });
        }
        if bits & 64 != 0 {
            out.push_str(if !keep && !many {
                    self.fragment.strip_prefix('#').unwrap_or(&self.fragment)
                } else { &self.fragment });
        }
        Ok(match format {
                2 => codec::unescape(&out, false),
                3 => codec::unescape_part(&out, true, bits == 32),
                _ => out,
            })
    }
}
