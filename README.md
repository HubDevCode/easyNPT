# NetPackeT — *NPT easy*

Simulatore di reti didattico scritto in Rust: gira su **Linux, Windows, macOS, Android**
e nel **browser** (web app installabile, a schermo intero).
Progetto originale: il comportamento della rete è implementato a partire dagli
standard pubblici (IEEE 802.3/802.11, RFC 791/792/826/2453/4861/4862, …).

## Avvio

```bash
cargo run --release -p npt-app                                # progetto vuoto
cargo run --release -p npt-app -- esempi/rip-tre-router.npt   # apre un esempio
cargo test -p npt-core                                         # test del motore
```

Gli esempi sono anche nel programma: **File → Esempi** (utile su web e Android).

## Piattaforme

Il programma non richiede software esterno per funzionare: è un solo eseguibile
(su web un file `.wasm`, su Android un `.apk`). Gli strumenti sotto servono solo per **compilarlo**.

| Piattaforma | Come si compila | Risultato |
|-------------|-----------------|-----------|
| Linux | `cargo build --release -p npt-app` | `target/release/npt-app` |
| Windows | su Windows: `cargo build --release -p npt-app`; da Linux: `rustup target add x86_64-pc-windows-gnu` + mingw-w64, poi `cargo build --release -p npt-app --target x86_64-pc-windows-gnu` | `npt-app.exe` |
| macOS | su un Mac: `./scripts/build-macos.sh` (Xcode Command Line Tools) | `dist/NPT easy.app` (universale Apple Silicon + Intel) |
| Web (PWA) | `./scripts/build-web.sh` (target `wasm32-unknown-unknown` + `wasm-bindgen-cli` della stessa versione del `Cargo.lock`) | `dist/web/` da pubblicare su un qualsiasi server statico (HTTPS) |
| Android | `./scripts/build-android.sh` (Android SDK + NDK, JDK, `cargo-ndk`) | `dist/npt-easy.apk` → `adb install -r dist/npt-easy.apk` |

La **web app** si installa dal pulsante *Installa l'app* (Chrome, Edge, Android) o da
*Condividi → Aggiungi a Home* (iPhone/iPad); installata si apre **a schermo intero** e funziona anche offline.
In ogni versione *Visualizza → Schermo intero* (o F11) attiva il tutto schermo.
Su telefono (Android e web) in verticale strumenti e dispositivi stanno in una barra orizzontale
in basso, da scorrere col dito; ruotando lo schermo tornano nella colonna a sinistra.

Il workflow `.github/workflows/build.yml` compila tutte le piattaforme su GitHub Actions
(macOS si può compilare solo su un Mac o lì) e pubblica la web app su GitHub Pages.

Note: l'APK e l'app macOS sono firmati solo "ad hoc"/debug; per Play Store e App Store
servono le chiavi dello sviluppatore. Su Android i progetti si salvano nella memoria
dell'app (*File → Salva / Apri*); sul web *Salva* scarica il file `.npt`.

## Struttura

| Cartella   | Contenuto |
|------------|-----------|
| `npt-core` | Motore di simulazione, senza interfaccia grafica: dispositivi, cavi, PDU, protocolli, salvataggio. Testato con `cargo test`. |
| `npt-app`  | Interfaccia grafica (egui/eframe), la stessa su desktop, Android e web. |
| `web`, `android`, `assets` | Pagina e manifest della web app, manifest Android, icone. |
| `scripts`  | Compilazione per web, Android e macOS. |
| `esempi`   | Reti di esempio in formato `.npt` (JSON). |

## Cosa funziona

**Interfaccia**
- Palette a sinistra (strumenti + dispositivi), pannello laterale destro con schede *Dettagli*, *Simulazione*, *PDU*
- Doppio clic su un dispositivo: finestra con *Config* (moduli grafici + "comandi IOS equivalenti"),
  *CLI* (router/switch), *Desktop* (Configurazione IP, Prompt dei comandi), *Servizi* (server: DHCP, DNS)
- Strumento *PDU semplice* (ping sorgente → destinazione) con elenco esiti, note sul canvas, zoom (Ctrl+rotella)
- Modalità tempo reale e simulazione (pacchetti animati colorati per protocollo, log eventi, ispettore OSI)

**Rete**
- Dispositivi: PC, Laptop (cavo + Wi-Fi), Server, Smartphone (Wi-Fi), Hub, Switch (24 Fa + 2 Gi, SVI `Vlan1`),
  Router (3 Gi + 2 seriali), Access Point
- Cavi: rame dritto/incrociato, fibra ottica (porte Gigabit), **seriale** per le dorsali: tra due router il
  cavo automatico è il seriale, disegnato **rosso con il fulmine**; collegamento punto-punto HDLC, senza ARP
- Wi-Fi: SSID, rete aperta o WPA2-PSK, area di copertura sull'area di lavoro, associazione automatica
  all'access point più vicino; gli smartphone chiedono l'indirizzo al DHCP appena si collegano
- Routing dinamico **RIP v1/v2** (network, version, auto-summary, passive-interface, redistribute static,
  default-information originate, split horizon, triggered update visibili in simulazione)
- **ACL** standard ed estese, numerate e con nome (`ip, icmp, udp, tcp`, wildcard, `host`, `any`, `eq/neq/lt/gt/range`,
  tipi ICMP), applicate in/out con contatori delle corrispondenze
- **NAT** statico, dinamico con pool e **PAT** (overload su interfaccia o pool)
- **IPv6**: link-local EUI-64, indirizzi statici ed EUI-64, `ipv6 unicast-routing`, rotte statiche,
  Neighbor Discovery, **SLAAC** (Router Solicitation/Advertisement), ping e traceroute IPv6
- Ethernet, ARP, switch con tabella MAC per VLAN, hub
- VLAN, porte access/trunk 802.1Q (VLAN nativa, allowed list), router-on-a-stick con sottointerfacce, SVI
- IPv4, rotte connesse e statiche, default gateway, TTL
- ICMP (echo, unreachable, TTL exceeded), traceroute
- DHCP (server su Server o Router, pool, indirizzi esclusi, relay con `ip helper-address`, APIPA se nessuno risponde)
- DNS (server con record A, `nslookup`, ping per nome)

**CLI in stile IOS** (abbreviazioni, `?`, `do`, `no`)
`enable`, `configure terminal`, `hostname`, `interface` / `interface range`, `ip address` / `ip address dhcp`,
`shutdown`, `description`, `switchport mode|access vlan|trunk native|allowed vlan`, `encapsulation dot1Q`,
`vlan` / `name`, `ip route`, `ip default-gateway`, `ip dhcp pool` / `network` / `default-router` / `dns-server`,
`ip dhcp excluded-address`, `ip helper-address`, `enable secret`, `banner motd`, `ping`, `traceroute`,
`clock rate`, `router rip` (`version`, `network`, `passive-interface`, `[no] auto-summary`, `redistribute static`, `default-information originate`),
`access-list`, `ip access-list standard|extended`, `ip access-group`, `ip nat inside|outside`, `ip nat pool`,
`ip nat inside source static|list … interface|pool … [overload]`, `ipv6 unicast-routing`, `ipv6 address … [eui-64|link-local]|autoconfig`,
`ipv6 enable`, `ipv6 route`,
`show running-config | ip interface brief | ip route | ip protocols | ip rip database | access-lists | ip nat translations|statistics | ipv6 interface brief | ipv6 route | ipv6 neighbors | vlan brief | mac address-table | interfaces [trunk] | arp | ip dhcp binding | cdp neighbors | version`,
`copy run start`, `write`, `clear [ip nat translation | access-list counters]`, `reload`.

**Prompt dei PC**: `ipconfig [/all|/renew|/release]` (con IPv6 e stato Wi-Fi), `ping [-n N]` e `tracert` (IPv4 e IPv6), `arp -a|-d`, `nslookup`, `cls`.

## Roadmap

1. ~~Base: dispositivi, cavi, IP, ARP, ICMP, switch, hub, router con rotte statiche~~
2. ~~CLI IOS, VLAN, trunk, router-on-a-stick, DHCP (+relay), DNS, traceroute, finestre dispositivo~~
3. ~~Routing dinamico: RIP v2~~
4. ~~ACL standard ed estese, NAT/PAT~~
5. ## zSwitch multilayer (L3), STP, EtherChannel, port-security
6. ## HTTP + browser web nel Desktop, e-mail, FTP
7. ~~Wireless (access point, laptop Wi-Fi, smartphone), IPv6, cavi seriali/fibra~~
8. ## Attività con verifica automatica per il docente
9. Pacchetti per le distribuzioni (AppImage, Flatpak, .deb) ~~e build Windows~~ (fatti: Windows, macOS, Android, web)

Per i test dell'interfaccia: `NPT_APRI=Router0@cli,PC0@prompt` apre le finestre indicate all'avvio
(schede: `config`, `cli`, `desktop`, `ip`, `prompt`, `servizi`).
