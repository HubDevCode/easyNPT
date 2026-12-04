//! NetPackeT core: motore di simulazione di rete, indipendente dall'interfaccia grafica.

pub mod acl;
pub mod addr;
pub mod cli;
mod clihelp;
pub mod device;
pub mod hostcmd;
pub mod ipv6;
pub mod nat;
pub mod packet;
pub mod rip;
pub mod sim;
pub mod stp;
pub mod wifi;

pub use addr::{Ipv4Cidr, Ipv6Cidr, Mac};
pub use device::{Device, DeviceId, DeviceKind, Interface, LinkId, StaticRoute};
pub use sim::{CableKind, Endpoint, EventKind, Link, Network, PingStatus};

#[cfg(test)]
mod tests;
