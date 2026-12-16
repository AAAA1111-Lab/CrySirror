// SPDX-License-Identifier: MPL-2.0
//! Relay sessions share the same domain-local packet switch, not a public
//! matchmaking service. No guest address ever becomes a host socket.
use super::*;
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
struct Registration {
    port: i32,
    network: i64,
    source: i64,
    node: i32,
}
#[derive(Default)]
pub(super) struct Routes {
    hosts: BTreeMap<i32, Registration>,
    events: BTreeMap<i32, VecDeque<i32>>,
    peers: BTreeMap<Endpoint, (i64, i32)>,
    stats: BTreeMap<(i32, i32), (u64, u64)>,
}
impl Routes {
    pub(super) fn remove(&mut self, id: i32) {
        self.hosts.remove(&id);
        self.events.remove(&id);
        self.peers.retain(|ep, _| ep.0 != id);
    }
    pub(super) fn drop_peer(&mut self, a: Endpoint, b: Endpoint) {
        self.peers.remove(&a);
        self.peers.remove(&b);
    }
    pub(super) fn identity(&self, ep: Endpoint) -> (i64, i32) {
        self.peers.get(&ep).copied().unwrap_or_default()
    }
    fn event(&mut self, h: i32, kind: i32) -> Net<()> {
        let q = self.events.entry(h).or_default();
        if q.len() >= MAX_EVENTS {
            return Err(NO_RESOURCES);
        }
        q.push_back(kind);
        Ok(())
    }
}
fn socket(b: &[u8]) -> Net<(String, i32)> {
    if b.len() < 4 {
        return Err(USAGE);
    }
    let port = u16::from_be_bytes([b[2], b[3]]) as i32;
    let ip = match u16::from_le_bytes([b[0], b[1]]) {
        2 if b.len() >= 8 => std::net::Ipv4Addr::new(b[4], b[5], b[6], b[7]).to_string(),
        23 | 10 if b.len() >= 24 => {
            std::net::Ipv6Addr::from(<[u8; 16]>::try_from(&b[8..24]).unwrap()).to_string()
        }
        _ => return Err(WRONG_OPERATION),
    };
    Ok((ip, port))
}
impl Switch {
    fn register(&mut self, id: i32, addr: &str, r: Registration) -> Net<()> {
        self.host(id)?;
        if !local_address(addr) {
            return Err(DNS_FAILURE);
        }
        if !(1..=65535).contains(&r.port) || r.network == 0 {
            return Err(USAGE);
        }
        if self.relay.hosts.contains_key(&id)
            || self
                .relay
                .hosts
                .values()
                .any(|v| v.port == r.port && v.network == r.network)
        {
            return Err(WRONG_OPERATION);
        }
        self.relay.event(id, CONNECT)?;
        self.relay.hosts.insert(id, r);
        Ok(())
    }
    fn join(
        &mut self,
        id: i32,
        addr: &str,
        r: Registration,
        special: i32,
        slot: i32,
        rate: i32,
        factor: f32,
    ) -> Net<i32> {
        self.host(id)?;
        if !local_address(addr) {
            return Err(DNS_FAILURE);
        }
        if slot < 0 || rate < 0 || !factor.is_finite() || factor < 0. {
            return Err(USAGE);
        }
        let (&target, &reg) = self
            .relay
            .hosts
            .iter()
            .find(|(_, t)| t.port == r.port && t.network == r.network)
            .ok_or(TIMEOUT)?;
        if reg.node == r.node || reg.source == r.source {
            return Err(WRONG_OPERATION);
        }
        let port = self.host(target)?.port;
        let conn = self.connect(id, addr, port, special, Simulator::default())?;
        let ep = (id, conn);
        let other = self.peer(ep)?.remote;
        for (endpoint, remote) in [(ep, reg), (other, r)] {
            let p = self.peer_mut(endpoint)?;
            Arc::make_mut(&mut p.config).relay_rate(rate, factor);
            p.tokens = p.config.burst();
            self.relay
                .peers
                .insert(endpoint, (remote.network, remote.node));
        }
        Ok(conn)
    }
    pub(super) fn relay_call(&mut self, vm: &mut Runtime, name: &str, a: &[Value]) -> Reply {
        let id = a[0].as_i32()?;
        let reg = |i: usize| -> R<Registration> {
            Ok(Registration {
                port: a[2].as_i32()?,
                network: a[i].as_i64()?,
                source: a[i + 1].as_i64()?,
                node: a[i + 2].as_i32()?,
            })
        };
        match name {
            "ConnectAsNetworkHost" => {
                let result = self.register(id, &text(vm, &a[1])?, reg(3)?);
                put(vm, &a[6], result.err().unwrap_or(0))?;
                Ok(None)
            }
            "ConnectToNetworkPeer" => {
                let res = self.join(
                    id,
                    &text(vm, &a[1])?,
                    reg(5)?,
                    a[3].as_i32()?,
                    a[4].as_i32()?,
                    a[8].as_i32()?,
                    a[9].as_f32()?,
                );
                status(vm, &a[10], res)
            }
            "DisconnectNetworkHost" => {
                let res = (|| -> Net<()> {
                    self.host(id)?;
                    if !self.relay.hosts.contains_key(&id) {
                        return Err(WRONG_OPERATION);
                    }
                    self.relay.event(id, DISCONNECT)?;
                    self.relay.hosts.remove(&id);
                    let eps = self
                        .relay
                        .peers
                        .keys()
                        .filter(|ep| ep.0 == id)
                        .copied()
                        .collect::<Vec<_>>();
                    for ep in eps {
                        self.disconnect(ep)?
                    }
                    Ok(())
                })();
                put(vm, &a[1], res.err().unwrap_or(0))?;
                Ok(None)
            }
            "ReceiveRelayEventFromHost" => {
                let err = self.host(id).err().unwrap_or(0);
                put(vm, &a[1], err)?;
                number(
                    self.relay
                        .events
                        .get_mut(&id)
                        .and_then(|q| q.pop_front())
                        .unwrap_or(NOTHING),
                )
            }
            "Internal_ConnectEndPoint" => {
                let n = a[2].as_i32()?;
                let special = a[3].as_i32()?;
                if !(4..=128).contains(&n) {
                    return status(vm, &a[4], Err(USAGE));
                }
                // 2018.2 passes a native buffer, 2019.4 a managed byte[].
                let bytes = match &a[1] {
                    Value::Object(_) => super::super::read(vm, &a[1], n)?,
                    other => vm.read_native(other.as_native_int()? as usize, n as usize)?,
                };
                status(
                    vm,
                    &a[4],
                    socket(&bytes).and_then(|(addr, port)| {
                        self.connect(id, &addr, port, special, Simulator::default())
                    }),
                )
            }
            "SetPacketStat" => {
                let key = (id, a[1].as_i32()?);
                if self.relay.stats.len() >= MAX_EVENTS && !self.relay.stats.contains_key(&key) {
                    return Err(host("UNet packet statistic limit"));
                }
                let v = self.relay.stats.entry(key).or_default();
                v.0 = v.0.saturating_add(a[2].as_i32()?.max(0) as u64);
                v.1 = v.1.saturating_add(a[3].as_i32()?.max(0) as u64);
                Ok(None)
            }
            _ => Err(host("unknown relay operation")),
        }
    }
}
#[test]
fn relay_isolation_and_endpoint() {
    assert_eq!(
        socket(&[2, 0, 0x01, 0xbb, 127, 0, 0, 1]),
        Ok(("127.0.0.1".into(), 443))
    );
    assert_eq!(socket(&[2, 0, 1, 2]), Err(WRONG_OPERATION));
    let mut s = Switch {
        started: true,
        ..Switch::default()
    };
    let mut cfg = Settings::default();
    cfg.channels = vec![0];
    let t = Topology::new_for_test(cfg);
    let a = s
        .add_host(t.clone(), "localhost", 0, false, (0, 0))
        .unwrap();
    let b = s.add_host(t, "localhost", 0, false, (0, 0)).unwrap();
    let server = Registration {
        port: 12345,
        network: 7,
        source: 1,
        node: 1,
    };
    let client = Registration {
        source: 2,
        node: 2,
        ..server
    };
    s.register(a, "localhost", server).unwrap();
    assert_eq!(
        s.join(
            b,
            "localhost",
            Registration {
                network: 8,
                ..client
            },
            0,
            0,
            500,
            1.
        ),
        Err(TIMEOUT)
    );
    let c = s.join(b, "localhost", client, 0, 0, 500, 1.).unwrap();
    let peer = s.peer((b, c)).unwrap();
    assert_eq!(peer.config.bandwidth(), 500);
    assert_eq!(s.relay.identity(peer.remote), (7, 2));
    s.disconnect((b, c)).unwrap();
    assert!(s.relay.peers.is_empty());
}
