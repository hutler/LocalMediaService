use std::net::Ipv4Addr;
#[cfg(windows)]
use std::ptr;
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::ERROR_BUFFER_OVERFLOW,
    NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp},
    Networking::WinSock::{AF_INET, SOCKADDR_IN},
};

#[derive(Clone, Copy, Debug)]
pub struct Lan {
    pub ip: Ipv4Addr,
    prefix: u8,
    #[cfg(windows)]
    pub mac: Option<[u8; 6]>,
}

impl Lan {
    pub const LOCAL: Self = Self {
        ip: Ipv4Addr::LOCALHOST,
        prefix: 32,
        #[cfg(windows)]
        mac: None,
    };

    pub fn allows(self, addr: Ipv4Addr) -> bool {
        addr.is_loopback()
            || (addr.to_bits() ^ self.ip.to_bits()).leading_zeros() >= self.prefix.into()
    }

    #[cfg(unix)]
    pub fn detect() -> Self {
        let interfaces = if_addrs::get_if_addrs().unwrap_or_default();
        let mut fallback = None;
        for it in interfaces {
            if !it.is_oper_up() {
                continue;
            }
            let if_addrs::IfAddr::V4(a) = it.addr else {
                continue;
            };
            if it.is_p2p || !a.ip.is_private() || !(1..32).contains(&a.prefixlen) {
                continue;
            }
            let lan = Self {
                ip: a.ip,
                prefix: a.prefixlen,
            };
            if it.name.starts_with("en") || it.name.starts_with("wl") || it.name.starts_with("eth")
            {
                return lan;
            }
            fallback.get_or_insert(lan);
        }
        fallback.unwrap_or(Self::LOCAL)
    }

    #[cfg(windows)]
    pub fn detect() -> Self {
        let mut size = 16384u32;
        // GetAdaptersAddresses returns a linked list backed by this aligned buffer.
        // No pointers into the buffer escape this function.
        let mut data = Vec::<u64>::new();
        unsafe {
            loop {
                data.resize((size as usize).div_ceil(8), 0);
                let result = GetAdaptersAddresses(
                    AF_INET.into(),
                    GAA_FLAG_INCLUDE_GATEWAYS,
                    ptr::null(),
                    data.as_mut_ptr().cast(),
                    &mut size,
                );
                match result {
                    ERROR_BUFFER_OVERFLOW => continue,
                    0 => break,
                    _ => return Self::LOCAL,
                }
            }
            let mut candidates = Vec::new();
            let mut adapter = data.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
            while let Some(a) = adapter.as_ref() {
                adapter = a.Next;
                if a.OperStatus != IfOperStatusUp
                    || !matches!(a.IfType, IF_TYPE_ETHERNET_CSMACD | IF_TYPE_IEEE80211)
                {
                    continue;
                }
                let mut unicast = a.FirstUnicastAddress;
                while let Some(u) = unicast.as_ref() {
                    unicast = u.Next;
                    let prefix = u.OnLinkPrefixLength;
                    if !(1..32).contains(&prefix) {
                        continue;
                    }
                    let Some(raw) = u.Address.lpSockaddr.cast::<SOCKADDR_IN>().as_ref() else {
                        continue;
                    };
                    if raw.sin_family != AF_INET {
                        continue;
                    }
                    let ip = Ipv4Addr::from(raw.sin_addr.S_un.S_addr.to_ne_bytes());
                    if ip.is_private() {
                        candidates.push((
                            (a.FirstGatewayAddress.is_null(), a.Ipv4Metric),
                            Self {
                                ip,
                                prefix,
                                mac: (a.PhysicalAddressLength == 6)
                                    .then(|| a.PhysicalAddress[..6].try_into().unwrap()),
                            },
                        ));
                    }
                }
            }
            candidates
                .into_iter()
                .min_by_key(|(k, _)| *k)
                .map_or(Self::LOCAL, |(_, l)| l)
        }
    }
}

#[test]
fn subnet_filter() {
    let lan = Lan {
        ip: Ipv4Addr::new(192, 168, 50, 144),
        prefix: 24,
        #[cfg(windows)]
        mac: None,
    };
    assert!(lan.allows(Ipv4Addr::new(192, 168, 50, 42)));
    assert!(lan.allows(Ipv4Addr::LOCALHOST));
    assert!(!lan.allows(Ipv4Addr::new(192, 168, 51, 2)));
    assert!(!Lan::LOCAL.allows(lan.ip));
}
