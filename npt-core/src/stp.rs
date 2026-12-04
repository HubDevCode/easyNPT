//! Spanning Tree semplificato (un solo albero per tutte le VLAN, come il CST di IEEE 802.1D).
//!
//! Se switch, hub e access point sono collegati da più percorsi (anelli, cavi doppi),
//! i broadcast girerebbero all'infinito moltiplicandosi. Qui, a ogni cambiamento della
//! topologia, si calcola l'albero: radice = bridge con l'ID più basso (MAC più basso),
//! ogni altro bridge raggiunge la radice per il percorso più corto, e le porte di switch
//! che chiuderebbero un anello vengono messe in stato *blocking*.

use crate::addr::Mac;
use crate::device::{DeviceId, DeviceKind};
use crate::sim::{Endpoint, Network};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

impl Network {
    /// Bridge ID: MAC più basso tra le interfacce del dispositivo (la priorità è uguale per tutti).
    pub(crate) fn bridge_id(&self, dev: DeviceId) -> Mac {
        self.devices[&dev].interfaces.iter().map(|i| i.mac).min().unwrap_or(Mac::BROADCAST)
    }

    /// Ricalcola le porte bloccate. Restituisce `true` se sono cambiate.
    pub(crate) fn update_stp(&mut self) -> bool {
        let is_bridge = |k: DeviceKind| k.is_l2();
        // Collegamenti attivi tra due bridge: (link, estremità a, estremità b).
        let mut edges: BTreeMap<DeviceId, Vec<(Mac, usize, Endpoint, Endpoint)>> = BTreeMap::new();
        for l in self.links.values() {
            let (Some(da), Some(db)) = (self.devices.get(&l.a.device), self.devices.get(&l.b.device)) else { continue };
            if !is_bridge(da.kind) || !is_bridge(db.kind) || !self.link_is_up(l) {
                continue;
            }
            let (ba, bb) = (self.bridge_id(l.a.device), self.bridge_id(l.b.device));
            edges.entry(l.a.device).or_default().push((bb, l.a.iface, l.a, l.b));
            edges.entry(l.b.device).or_default().push((ba, l.b.iface, l.b, l.a));
        }
        for v in edges.values_mut() {
            v.sort_by_key(|(bid, port, ..)| (*bid, *port));
        }

        // Radici in ordine di bridge ID: gli switch vengono prima di hub e access point.
        let mut nodes: Vec<DeviceId> = edges.keys().copied().collect();
        nodes.sort_by_key(|d| (self.devices[d].kind != DeviceKind::Switch, self.bridge_id(*d)));
        let mut cost: BTreeMap<DeviceId, u32> = BTreeMap::new();
        let mut tree: BTreeSet<(Endpoint, Endpoint)> = BTreeSet::new();
        for root in nodes {
            if cost.contains_key(&root) {
                continue;
            }
            cost.insert(root, 0);
            let mut queue = VecDeque::from([root]);
            while let Some(n) = queue.pop_front() {
                let c = cost[&n];
                for &(_, _, here, there) in edges.get(&n).into_iter().flatten() {
                    if cost.contains_key(&there.device) {
                        continue;
                    }
                    cost.insert(there.device, c + 1);
                    tree.insert((here, there));
                    tree.insert((there, here));
                    queue.push_back(there.device);
                }
            }
        }

        // Ogni collegamento fuori dall'albero viene bloccato sul lato dello switch più lontano dalla radice.
        let mut blocked = BTreeSet::new();
        for v in edges.values() {
            for &(_, _, here, there) in v {
                if here.device > there.device || tree.contains(&(here, there)) {
                    continue;
                }
                let key = |e: Endpoint| (cost.get(&e.device).copied().unwrap_or(u32::MAX), self.bridge_id(e.device), e.iface);
                let sw = |e: Endpoint| self.devices[&e.device].kind == DeviceKind::Switch;
                let (far, near) = if key(here) > key(there) { (here, there) } else { (there, here) };
                if sw(far) {
                    blocked.insert((far.device, far.iface));
                } else if sw(near) {
                    blocked.insert((near.device, near.iface));
                }
                // Anelli di soli hub/access point: non c'è una porta che si possa bloccare.
            }
        }

        if blocked == self.stp_blocked {
            return false;
        }
        self.stp_blocked = blocked;
        // Cambio di topologia: le tabelle MAC degli switch ripartono da zero.
        for d in self.devices.values_mut().filter(|d| d.kind == DeviceKind::Switch) {
            d.state.mac_table.clear();
        }
        true
    }

    /// La porta di switch è bloccata dallo Spanning Tree?
    pub fn port_blocked(&self, ep: Endpoint) -> bool {
        self.stp_blocked.contains(&(ep.device, ep.iface))
    }
}
