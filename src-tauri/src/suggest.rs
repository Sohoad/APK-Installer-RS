//! IP / port autocomplete for the "add wireless device" form.
//!
//! Candidates come from (in priority order): saved wireless records, mDNS
//! services reported by adb, currently connected ADB devices, the local ARP
//! table, and finally subnet guesses (own address / likely gateway).

use serde::Serialize;
use std::net::Ipv4Addr;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IpSuggestion {
    pub ip: String,
    pub port: Option<u16>,
    /// history | mdns | connected | lan | guess | input
    pub source: String,
    pub title: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PoolItem {
    pub ip: String,
    pub port: Option<u16>,
    pub source: &'static str,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Subnet {
    /// e.g. "192.168.1."
    pub prefix: String,
    pub local_ip: String,
}

#[derive(Debug, Clone, Default)]
pub struct LanCache {
    pub subnets: Vec<Subnet>,
    pub arp_ips: Vec<String>,
}

fn source_rank(source: &str) -> u8 {
    match source {
        "history" => 0,
        "mdns" => 1,
        "connected" => 2,
        "lan" => 3,
        "guess" => 4,
        "input" => 5,
        _ => 6,
    }
}

fn is_valid_ipv4(s: &str) -> bool {
    s.parse::<Ipv4Addr>().is_ok()
}

/// Returns suggestions for what the user has typed into the IP field.
/// `raw` may be a partial address ("192.168.1."), a full address, or a pasted
/// "ip:port" (only the host part is used for matching).
pub fn suggest(raw: &str, pool: &[PoolItem], subnets: &[Subnet], limit: usize) -> Vec<IpSuggestion> {
    let mut input = raw.trim().to_string();
    if let Some((h, _)) = input.rsplit_once(':') {
        input = h.trim().to_string();
    }
    if input.is_empty() {
        return suggest_empty(pool, subnets, limit);
    }
    // Only digits and dots can be part of an IPv4 prefix.
    if !input.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return Vec::new();
    }

    let mut items: Vec<PoolItem> = Vec::new();
    for p in pool {
        if p.ip.starts_with(&input) {
            items.push(p.clone());
        }
    }

    // Predict candidates from the local subnets.
    let mut guesses: Vec<PoolItem> = Vec::new();
    if input.matches('.').count() <= 3 {
        for sn in subnets {
            if sn.prefix.is_empty() {
                continue;
            }
            if sn.prefix.starts_with(&input) {
                // User is typing a prefix of our own subnet: predict own IP and
                // the most common gateway address, in case ARP has no entry.
                let gw = format!("{}1", sn.prefix);
                guesses.push(PoolItem {
                    ip: gw,
                    port: None,
                    source: "guess",
                    title: Some("推测：常见网关地址".into()),
                });
                guesses.push(PoolItem {
                    ip: sn.local_ip.clone(),
                    port: None,
                    source: "guess",
                    title: Some("推测：本机局域网地址".into()),
                });
            }
        }
    }
    if is_valid_ipv4(&input) {
        // Always allow the exact typed address; attach a port if we know one.
        items.push(PoolItem {
            ip: input.clone(),
            port: None,
            source: "input",
            title: None,
        });
    }

    // Only add guesses if nothing real was found for this prefix.
    if items.is_empty() {
        items.extend(guesses);
    }

    dedupe_and_sort(items, limit)
}

fn suggest_empty(pool: &[PoolItem], subnets: &[Subnet], limit: usize) -> Vec<IpSuggestion> {
    let mut items: Vec<PoolItem> = Vec::new();
    for p in pool {
        if !matches!(p.source, "lan") {
            items.push(p.clone());
        }
    }
    for sn in subnets {
        items.push(PoolItem {
            ip: format!("{}1", sn.prefix),
            port: None,
            source: "guess",
            title: Some("推测：常见网关地址".into()),
        });
        items.push(PoolItem {
            ip: sn.local_ip.clone(),
            port: None,
            source: "guess",
            title: Some("推测：本机局域网地址".into()),
        });
    }
    dedupe_and_sort(items, limit)
}

fn dedupe_and_sort(items: Vec<PoolItem>, limit: usize) -> Vec<IpSuggestion> {
    let mut out: Vec<IpSuggestion> = Vec::new();
    for item in items {
        if !is_valid_ipv4(&item.ip) {
            continue;
        }
        if let Some(existing) = out.iter_mut().find(|s| s.ip == item.ip && s.port == item.port) {
            // Keep the higher-priority source, but fill a missing title.
            if source_rank(&item.source) < source_rank(&existing.source) {
                existing.source = item.source.to_string();
            }
            if existing.title.is_none() {
                existing.title = item.title.clone();
            }
            continue;
        }
        // Same IP with different ports is allowed (e.g. old port in history
        // plus the fresh mDNS port), but avoid flooding the list with guesses
        // for an IP that already has concrete entries.
        if item.source == "guess" && out.iter().any(|s| s.ip == item.ip) {
            continue;
        }
        if item.source == "input" && out.iter().any(|s| s.ip == item.ip) {
            continue;
        }
        if out.len() >= limit {
            break;
        }
        out.push(IpSuggestion {
            ip: item.ip,
            port: item.port,
            source: item.source.to_string(),
            title: item.title,
        });
    }
    out.sort_by(|a, b| {
        source_rank(&a.source)
            .cmp(&source_rank(&b.source))
            .then_with(|| a.ip.cmp(&b.ip))
            .then_with(|| b.port.is_some().cmp(&a.port.is_some()))
    });
    out.truncate(limit);
    out
}

/// Extracts plausible IPv4 hosts from Windows `arp -a` output.
pub fn parse_arp(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        let mut parts = trimmed.split_whitespace();
        let Some(ip) = parts.next() else { continue };
        let Some(mac) = parts.next() else { continue };
        if !is_valid_ipv4(ip) {
            continue;
        }
        // MAC column uses '-' on Windows and ':' on Unix; require 5 separators.
        let sep_count = mac.matches('-').count() + mac.matches(':').count();
        if sep_count != 5 {
            continue;
        }
        if mac.eq_ignore_ascii_case("ff-ff-ff-ff-ff-ff") || mac.eq_ignore_ascii_case("00-00-00-00-00-00")
        {
            continue;
        }
        let Ok(v4) = ip.parse::<Ipv4Addr>() else { continue };
        let o = v4.octets();
        if v4.is_loopback() || v4.is_multicast() || v4.is_broadcast() || v4.is_unspecified() {
            continue;
        }
        // Skip subnet broadcast style addresses and link-local noise.
        if o[3] == 255 || (o[0] == 169 && o[1] == 254) {
            continue;
        }
        if !out.contains(&ip.to_string()) {
            out.push(ip.to_string());
        }
    }
    out
}

/// Snapshot of the machine's LAN interfaces and ARP neighbours.
pub fn collect_lan() -> LanCache {
    let mut cache = LanCache::default();
    if let Ok(addrs) = if_addrs::get_if_addrs() {
        for iface in addrs {
            if iface.is_loopback() {
                continue;
            }
            if let std::net::IpAddr::V4(v4) = iface.ip() {
                if v4.is_loopback() || v4.is_link_local() || v4.is_unspecified() {
                    continue;
                }
                let o = v4.octets();
                let prefix = format!("{}.{}.{}.", o[0], o[1], o[2]);
                if !cache.subnets.iter().any(|s| s.prefix == prefix) {
                    cache.subnets.push(Subnet {
                        prefix,
                        local_ip: v4.to_string(),
                    });
                }
            }
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("arp");
        cmd.args(["-a"]);
        cmd.creation_flags(0x0800_0000);
        if let Ok(out) = cmd.output() {
            let text = String::from_utf8_lossy(&out.stdout);
            cache.arp_ips = parse_arp(&text);
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(out) = std::process::Command::new("ip").args(["neigh"]).output() {
            let text = String::from_utf8_lossy(&out.stdout);
            cache.arp_ips = parse_arp(&text);
        }
    }
    cache
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool() -> Vec<PoolItem> {
        vec![
            PoolItem { ip: "192.168.1.25".into(), port: Some(44429), source: "history", title: Some("M098FE".into()) },
            PoolItem { ip: "192.168.1.88".into(), port: Some(5555), source: "lan", title: None },
            PoolItem { ip: "192.168.1.25".into(), port: Some(34041), source: "mdns", title: Some("adb-abc".into()) },
            PoolItem { ip: "10.0.0.8".into(), port: Some(37000), source: "connected", title: None },
        ]
    }

    fn subnets() -> Vec<Subnet> {
        vec![Subnet { prefix: "192.168.1.".into(), local_ip: "192.168.1.10".into() }]
    }

    #[test]
    fn prefix_matches_history_and_mdns() {
        let res = suggest("192.168.1.2", &pool(), &subnets(), 8);
        let ips: Vec<&str> = res.iter().map(|s| s.ip.as_str()).collect();
        assert!(ips.contains(&"192.168.1.25"));
        assert_eq!(res[0].source, "history");
        assert_eq!(res.iter().find(|s| s.source == "history").unwrap().port, Some(44429));
        assert_eq!(res.iter().find(|s| s.source == "mdns").unwrap().port, Some(34041));
    }

    #[test]
    fn prefix_lists_only_matching() {
        let res = suggest("10.0.", &pool(), &subnets(), 8);
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].ip, "10.0.0.8");
    }

    #[test]
    fn typed_subnet_predicts_gateway_and_local() {
        let res = suggest("192.168", &pool(), &subnets(), 8);
        // Real candidates under the prefix should come first, guesses hidden.
        assert!(res.iter().all(|s| s.ip.starts_with("192.168")));
        let empty_pool: Vec<PoolItem> = vec![];
        let res = suggest("192.168.1.", &empty_pool, &subnets(), 8);
        let ips: Vec<&str> = res.iter().map(|s| s.ip.as_str()).collect();
        assert!(ips.contains(&"192.168.1.1"));
        assert!(ips.contains(&"192.168.1.10"));
        assert!(res.iter().all(|s| s.source == "guess"));
    }

    #[test]
    fn exact_ip_kept_and_port_autofilled() {
        let res = suggest("192.168.1.25", &pool(), &subnets(), 8);
        assert!(res.iter().any(|s| s.ip == "192.168.1.25" && s.port == Some(44429)));
    }

    #[test]
    fn pasted_ip_port_is_tolerated() {
        let res = suggest("192.168.1.88:5555", &pool(), &subnets(), 8);
        assert!(res.iter().any(|s| s.ip == "192.168.1.88" && s.port == Some(5555)));
    }

    #[test]
    fn invalid_chars_yield_nothing() {
        assert!(suggest("abc", &pool(), &subnets(), 8).is_empty());
    }

    #[test]
    fn empty_input_lists_history_then_mdns() {
        let res = suggest("", &pool(), &subnets(), 8);
        assert_eq!(res[0].source, "history");
        assert!(res.iter().any(|s| s.source == "mdns"));
        assert!(res.iter().any(|s| s.source == "connected"));
    }

    #[test]
    fn arp_parsing() {
        let text = "Interface: 192.168.1.10 --- 0x8\n  Internet Address      Physical Address      Type\n  192.168.1.1           00-11-22-33-44-55     dynamic\n  192.168.1.25          11-22-33-44-55-66     dynamic\n  192.168.1.255         ff-ff-ff-ff-ff-ff     static\n  224.0.0.22            01-00-5e-00-00-16     static\n  169.254.3.3           aa-bb-cc-dd-ee-ff     dynamic\n";
        let ips = parse_arp(text);
        assert_eq!(ips, vec!["192.168.1.1".to_string(), "192.168.1.25".to_string()]);
    }
}
