# NetPackeT — *NPT easy* 2.1

**NPT easy** è un simulatore di reti didattico scritto in Rust. Si disegna una rete
trascinando dispositivi (router, switch, hub, access point, PC, laptop, server, smartphone)
su un'area di lavoro, li si collega con i cavi, li si configura con moduli grafici o con
una riga di comando in stile IOS, e poi si osserva il traffico: in **tempo reale** (i pacchetti
arrivano subito) oppure in **simulazione**, passo dopo passo, con le buste colorate che
viaggiano sui cavi e un ispettore che scompone ogni pacchetto nei livelli del modello OSI.

Gira su **Linux, Windows, macOS, Android** e nel **browser** (web app installabile, a schermo
intero, funzionante anche offline), con la stessa interfaccia ovunque.

**Provala subito nel browser: https://easy-npt.vercel.app** · **Scarica i programmi:
[pagina delle release](https://github.com/HubDevCode/easyNPT/releases/latest)**

È un progetto originale: il comportamento della rete è implementato a partire dagli standard
pubblici (IEEE 802.3, 802.1Q, 802.11; RFC 791, 792, 826, 2131, 1035, 2453, 3022, 4291, 4861,
4862, …). Nomi, icone e modelli dei dispositivi sono propri del progetto.

---

## Indice

1. [Avvio rapido](#1-avvio-rapido)
2. [Guida all'interfaccia](#2-guida-allinterfaccia)
3. [Dispositivi](#3-dispositivi)
4. [Cavi e collegamenti](#4-cavi-e-collegamenti)
5. [Come funziona il motore di simulazione](#5-come-funziona-il-motore-di-simulazione)
6. [Protocolli simulati, uno per uno](#6-protocolli-simulati-uno-per-uno)
7. [Riga di comando IOS (router e switch)](#7-riga-di-comando-ios-router-e-switch)
8. [Prompt dei comandi dei terminali](#8-prompt-dei-comandi-dei-terminali)
9. [Reti di esempio](#9-reti-di-esempio)
10. [Formato dei file `.npt`](#10-formato-dei-file-npt)
11. [Com'è composto il software](#11-comè-composto-il-software)
12. [Compilazione e piattaforme](#12-compilazione-e-piattaforme)
13. [Test](#13-test)
14. [Strumenti per lo sviluppo](#14-strumenti-per-lo-sviluppo)
15. [Limiti noti](#15-limiti-noti)
16. [Roadmap](#16-roadmap)

---

## 1. Avvio rapido

Serve solo la toolchain Rust (edizione 2024, `rustup` stabile).

```bash
cargo run --release -p npt-app                                # progetto vuoto
cargo run --release -p npt-app -- esempi/rip-tre-router.npt   # apre un file .npt
cargo test -p npt-core                                        # test del motore
```

Primo laboratorio in un minuto:

1. Nella colonna di sinistra scegli **PC** e clicca due volte sull'area di lavoro: compaiono `PC0` e `PC1`.
2. Scegli **Switch** e clicca in mezzo: compare `Switch0`.
3. Scegli lo strumento **🔌 Cavo**, clicca `PC0` e poi `Switch0`, conferma le porte con *Collega*. Ripeti per `PC1`.
4. Doppio clic su `PC0` → scheda **Desktop** → **Configurazione IP**: `192.168.1.10`, maschera `255.255.255.0`, *Applica*. Su `PC1` metti `192.168.1.11`.
5. Strumento **✉ PDU**: clicca `PC0` e poi `PC1`. Nella scheda *PDU* del pannello destro l'esito diventa ✔.
6. Passa a **⏱ Simulazione**, crea un'altra PDU e premi **▶**: vedrai prima l'ARP (giallo) e poi l'ICMP viaggiare sui cavi.

Gli esempi già pronti sono anche dentro il programma: **File → Esempi**.

---

## 2. Guida all'interfaccia

La finestra principale è divisa in cinque zone:

```
┌──────────────────────────────────────────────────────────────────────┐
│ NPT easy  File  Modifica  Visualizza  Aiuto     ≡  ⏱ Simulazione  ⚡ Tempo reale │  barra superiore
├────────┬───────────────────────────────────────────────┬─────────────┤
│Strum.  │                                               │ Dettagli    │
│ ▸ Sel. │                                               │ Simulazione │
│ 🔌Cavo │          area di lavoro (griglia)             │ PDU         │
│ ✉ PDU  │                                               │             │
│ 🗒 Nota │                                               │  pannello   │
│ 🗑 Elim.│                                               │  laterale   │
│Dispos. │                                               │             │
│ Router │                                               │             │
│ …      │                                               │             │
├────────┴───────────────────────────────────────────────┴─────────────┤
│ barra di stato: suggerimenti e messaggi                               │
└──────────────────────────────────────────────────────────────────────┘
```

### 2.1 Barra superiore e menu

| Menu | Voci |
|------|------|
| **File** | *Nuovo* (Ctrl+N), *Apri…* (Ctrl+O), *Salva* (Ctrl+S), *Salva con nome…*, *Esempi* (le reti incorporate), *Esci* (non sul web) |
| **Modifica** | *Elimina selezione* (Canc), *Azzera tabelle ARP/MAC di tutti* (svuota lo stato dinamico di tutta la rete) |
| **Visualizza** | *Zoom +*, *Zoom −*, *Zoom 100% / centra*, *Schermo intero* (F11) |
| **Aiuto** | *Guida rapida* (riassunto dei comandi), *Informazioni su NPT easy* (versione) |

A destra ci sono tre interruttori: **≡** mostra/nasconde il pannello laterale, **⏱ Simulazione**
e **⚡ Tempo reale** scelgono la modalità. Sugli schermi stretti diventano solo icone.

Il titolo della finestra mostra il nome del file e un pallino `•` se ci sono modifiche non salvate.

### 2.2 Palette: strumenti e dispositivi

**Strumenti**

| Strumento | Funzione |
|-----------|----------|
| **Seleziona** | Clic per selezionare un dispositivo, un cavo o una nota; trascina per spostare i dispositivi; trascina lo sfondo per spostare la vista; doppio clic per aprire la finestra del dispositivo. |
| **🔌 Cavo** | Clic sul primo dispositivo, poi sul secondo: si apre la finestra *Collega con un cavo* con il tipo di cavo e le porte (vedi §4). Lo smartphone non accetta cavi. |
| **✉ PDU semplice** | Clic sulla sorgente, poi sulla destinazione: invia un ping (ICMP Echo). Usa IPv4 se entrambi hanno un indirizzo IPv4, altrimenti l'IPv6 globale della destinazione. Gli hub non possono essere sorgente. |
| **🗒 Nota** | Clic sull'area di lavoro per aggiungere una nota di testo, modificabile nel pannello *Dettagli*. |
| **🗑 Elimina** | Clic su un dispositivo, un cavo o una nota per eliminarli. |

**Dispositivi**: clic su un tipo, poi clic sull'area di lavoro per posarlo. Il nome viene
assegnato in automatico (`Router0`, `Switch1`, `PC2`, …) ed è sempre unico.

Su telefono in verticale (Android e web) strumenti e dispositivi stanno in una **barra
orizzontale in basso** da scorrere col dito; ruotando lo schermo tornano nella colonna a sinistra.

### 2.3 Area di lavoro

- **Griglia** di sfondo, **zoom** dal 30% al 300% con Ctrl+rotella o con due dita (pinch), centrato sul puntatore; **pan** trascinando lo sfondo (o col tasto centrale del mouse).
- **Dispositivi** con icone vettoriali originali, nome sotto l'icona; passando sopra col mouse un *tooltip* elenca porte, IP, stato e a chi è collegata ogni porta.
- **Cavi** disegnati secondo il tipo: rame dritto linea continua, rame incrociato tratteggiato, fibra arancione, **seriale rosso con il fulmine** a zig-zag al centro.
- **Spie di porta** a ogni estremità dei cavi: verde se la porta è *up/up*, **arancione** se è bloccata dallo Spanning Tree (§6.2), rossa altrimenti (spenta, scollegata, VLAN inesistente…), con il nome breve della porta (`Gi0/0`, `Fa0/1`, `Se0/0/0`).
- **Copertura Wi-Fi**: ogni access point ha un cerchio azzurro che mostra la portata del segnale (più intenso quando è selezionato); i client associati sono uniti all'AP da una linea tratteggiata azzurra.
- **Buste** in modalità simulazione: ogni frame in viaggio è una busta colorata secondo il protocollo (legenda nel pannello *Simulazione*).
- **Anteprima**: mentre si sceglie la seconda estremità di un cavo o di una PDU, una linea tratteggiata segue il puntatore.
- Con l'area vuota compare un messaggio che spiega come iniziare.

### 2.4 Pannello laterale

**Dettagli** — mostra l'elemento selezionato:

- *Dispositivo*: nome, tipo e modello, pulsante *Apri configurazione*, tabella delle interfacce (porta, stato, IP/VLAN, a cosa è collegata), gateway, DNS, indirizzi IPv6, stato Wi-Fi (per i client: a quale AP sono associati; per gli AP: SSID, sicurezza, canale, elenco client), e le tabelle dinamiche: **routing** (con codici `C`, `L`, `S`, `R`, `S*`), **ARP**, **tabella MAC** dello switch per VLAN, **database VLAN**, **NAT** (statiche e traduzioni attive), **ACL** con contatori per regola, **lease DHCP**.
- *Cavo*: tipo, estremità e porte, pulsante *Rimuovi cavo*.
- *Nota*: testo modificabile e pulsante *Elimina nota*.

**Simulazione** — controlli della modalità passo-passo:

- **▶ / ⏸** avvia o mette in pausa l'animazione; **⏭ Avanti** avanza di un tick; **⟲ Reset** cancella eventi, pacchetti in volo e tabelle dinamiche.
- Cursore della **velocità** (da 0,25× a 6×).
- **Legenda** dei colori: ICMP, ARP, DHCP, DNS, RIP, ICMPv6, NDP.
- **Elenco eventi**: una riga per ogni evento (tick, dispositivo, tipo — *Creato, Inviato, Ricevuto, Scartato, Info, Successo, Fallito* — e spiegazione, ad esempio `ACL 101 (in): bloccato dalla regola 20` o `VLAN 10: MAC sconosciuto, flooding`).
- **Dettagli PDU (livelli OSI)**: cliccando un evento si vede il pacchetto scomposto livello per livello (L2 Ethernet/802.1Q/HDLC, L3 IPv4/IPv6/ARP, L4 ICMP/UDP, L7 DHCP/DNS/RIP) con tutti i campi.

**PDU** — l'elenco dei ping creati con lo strumento ✉: sorgente, destinazione, IP, esito
(⏳ in corso, ✔ riuscito, ✖ fallito con il motivo). Pulsanti *Nuova PDU*, *Rinvia tutte*,
*Elimina tutte* e ✖ per eliminarne una.

### 2.5 Finestra del dispositivo (doppio clic)

Ogni dispositivo si apre in una finestra propria (se ne possono tenere aperte più insieme).
Le schede disponibili dipendono dal tipo:

| Scheda | Dispositivi | Contenuto |
|--------|-------------|-----------|
| **Config** | tutti | Configurazione con moduli grafici |
| **CLI** | Router, Switch | Console IOS (§7) |
| **Desktop** | PC, Laptop, Server, Smartphone | Configurazione IP e Prompt dei comandi (§8) |
| **Servizi** | Server | DHCP e DNS |

#### Config

A sinistra l'elenco delle sezioni, a destra il modulo, in basso il riquadro **"Comandi IOS
equivalenti"**: ogni volta che si preme *Applica* il programma traduce il modulo in comandi IOS,
li esegue sulla CLI del dispositivo e li mostra lì. È un modo per imparare la sintassi dei
comandi partendo dall'interfaccia grafica. Ogni comando digitato nella scheda CLI fa ricaricare
i moduli, che mostrano quindi sempre la configurazione in uso (anche dopo un `no interface`).

- **Impostazioni** (globale): hostname / nome visualizzato, default gateway (terminali e switch), server DNS.
- **Routing statico** (router): aggiunta e rimozione di rotte `rete / maschera / next hop`.
- **RIP** (router): attivazione, versione (predefinita, 1 o 2), auto-summary, reti annunciate (scritte a mano o aggiunte con un clic tra le reti delle interfacce) e rotte imparate. Interfacce passive, redistribuzione delle statiche e default-information originate si impostano dalla CLI.
- **ACL e NAT** (router): creazione di ACL standard/estese digitando la regola (es. `deny icmp any host 10.0.0.1 echo`), elenco delle regole con contatori, eliminazione; NAT statico (locale ↔ globale), pool NAT, PAT (overload) sull'IP di un'interfaccia.
- **Wi-Fi** (access point, laptop, smartphone): SSID (1–32 caratteri), sicurezza *Aperta* o *WPA2-PSK* (password di almeno 8 caratteri), canale 1–13. Per l'AP elenca i client associati; per i client mostra a quale AP sono collegati o perché non lo sono.
- **Database VLAN** (switch): aggiunta di una VLAN con numero e nome (rifarlo con lo stesso numero la rinomina) e rimozione (la 1 non si può eliminare).
- **Interfacce**: una voce per porta con pallino verde/rosso. Per ogni porta: stato e collegamento, MAC, interruttore *Porta accesa*, descrizione, IP e maschera (puntata, `/24` o solo `24`), IP helper (relay DHCP), VLAN dot1Q delle sottointerfacce, indirizzi IPv6 e link-local, ACL in ingresso e in uscita, lato NAT (no / inside / outside). Sulle porte di switch: modalità *Access* o *Trunk*, VLAN di accesso, VLAN nativa, VLAN permesse.

#### CLI

Console testuale con riga di input, prompt che cambia con la modalità, cronologia dei comandi
con **↑ / ↓**, scorrimento automatico, pulsanti *Pulisci* e *Copia tutto*. All'apertura mostra il
banner MOTD (se configurato) e il modello del dispositivo.

#### Desktop

- **Configurazione IP**: per ogni scheda di rete, *DHCP* o *Statico* (IP, maschera, gateway, DNS) con il pulsante *Richiedi indirizzo DHCP*. *Applica* controlla prima tutti i campi e cambia la configurazione solo se sono tutti validi; un gateway fuori dalla rete viene applicato ma segnalato; per IPv6, *Automatico (SLAAC)* con *Richiedi al router* oppure *Statico* (indirizzo, gateway IPv6); mostra sempre il link-local.
- **Prompt dei comandi**: console stile Windows (`C:\>`) con i comandi del §8.

#### Servizi (Server)

- **DHCP**: interruttore *Servizio attivo*; pool con nome, gateway, server DNS, IP iniziale, maschera e numero massimo di utenti; aggiunta, modifica e rimozione dei pool; elenco dei lease assegnati.
- **DNS**: interruttore *Servizio attivo*; record A (nome → indirizzo) con aggiunta e rimozione.

### 2.6 Tempo reale e simulazione

- **⚡ Tempo reale** (predefinita): ogni azione (ping, comando, DHCP) viene eseguita fino al completamento prima di tornare all'interfaccia. Il risultato è immediato.
- **⏱ Simulazione**: le PDU vengono messe in coda e il tempo avanza solo con ▶ o ⏭. Ogni tick le buste percorrono un cavo; nell'elenco eventi si legge cosa fa ogni dispositivo. Tornando al tempo reale, il traffico rimasto viene completato.

### 2.7 Salvataggio

| Piattaforma | Apri | Salva |
|-------------|------|-------|
| Desktop | finestra di dialogo nativa | file `.npt` dove si vuole |
| Web | selettore di file del browser | *download* del file `.npt` |
| Android | elenco *Progetti* nella memoria dell'app | nella memoria dell'app, con nome |

**Modifiche non salvate.** Se il progetto ha modifiche non salvate (pallino `•` nel titolo),
*Nuovo*, *Apri*, *Esempi*, *Esci*, la chiusura della finestra e l'apertura di un progetto su
Android chiedono prima conferma con la finestra *Modifiche non salvate*: **Salva prima**,
**Scarta le modifiche** o **Annulla**. Sul web il browser avvisa prima di chiudere o ricaricare
la scheda.

### 2.8 Scorciatoie

| Tasto | Azione |
|-------|--------|
| Ctrl+N / Ctrl+O / Ctrl+S | Nuovo / Apri / Salva |
| Canc / Backspace | Elimina la selezione |
| Esc | Torna allo strumento Seleziona (annulla cavo o PDU in corso) |
| F11 | Schermo intero |
| Ctrl+rotella, pinch | Zoom |
| Trascina lo sfondo / tasto centrale | Sposta la vista |
| ↑ / ↓ nelle console | Cronologia dei comandi |
| Invio / Esc nella finestra del cavo | Collega / Annulla |

Le scorciatoie non valgono mentre si scrive in un campo di testo: Ctrl+N nella CLI, ad
esempio, non cancella il progetto, e Invio in una console non conferma la finestra del cavo.

---

## 3. Dispositivi

| Dispositivo | Modello | Porte | Livello | Note |
|-------------|---------|-------|---------|------|
| **Router** | NPT-R3G2S | `GigabitEthernet0/0-2`, `Serial0/0/0-1` | 3 | Porte **spente** all'avvio, come sui router reali (`no shutdown`). Routing statico e RIP, ACL, NAT, DHCP server e relay, IPv6. CLI IOS. |
| **Switch** | NPT-SW24 | `FastEthernet0/1-24`, `GigabitEthernet0/1-2`, SVI `Vlan1` | 2 | Tabella MAC per VLAN, porte access/trunk 802.1Q, Spanning Tree automatico, SVI di gestione con `ip default-gateway`. CLI IOS. |
| **Hub** | NPT-Hub8 | `Port0-7` | 1 | Ripete ogni frame su tutte le altre porte. |
| **Access Point** | NPT-AP | `FastEthernet0`, `Wireless0` | 2 | Bridge tra cavo e radio, SSID, aperta o WPA2-PSK, canale, area di copertura. |
| **PC** | NPT-PC | `FastEthernet0` | host | IP statico o DHCP, IPv6, gateway, DNS, prompt dei comandi. |
| **Laptop** | NPT-Laptop | `FastEthernet0`, `Wireless0` | host | Come il PC, ma anche Wi-Fi. |
| **Server** | NPT-Server | `FastEthernet0` | host | Come il PC, più i servizi DHCP e DNS. |
| **Smartphone** | NPT-Phone | `Wireless0` | host | Solo Wi-Fi; chiede l'indirizzo al DHCP appena si associa. |

Ogni interfaccia riceve un MAC univoco "amministrato localmente" (`024e.0000.0001`, …).
I nomi delle interfacce si possono sempre scrivere abbreviati: `g0/0`, `fa0/1`, `se0/0/0`,
`gig 0/0.10`, `vlan 1`.

**Interfacce logiche** che si creano da CLI:
- **sottointerfacce** di router (`interface g0/0.10` + `encapsulation dot1Q 10`) per il router-on-a-stick, solo su porte Ethernet fisiche (non esistono sotto-sottointerfacce né sottointerfacce seriali);
- **SVI** di switch (`interface vlan 10`).

---

## 4. Cavi e collegamenti

| Cavo | Disegno | Dove si usa |
|------|---------|-------------|
| **Rame dritto** | linea continua | tra dispositivi di livello diverso (PC–switch, switch–router, AP–switch) |
| **Rame incrociato** | tratteggiato | tra dispositivi dello stesso livello (PC–PC, switch–switch, router–router su Gigabit, PC–router) |
| **Fibra ottica** | arancione | solo tra due porte **GigabitEthernet** |
| **Seriale** | **rosso con il fulmine** | solo tra due porte **Serial** di due router: la dorsale WAN |

Quando si collegano due dispositivi con lo strumento Cavo:

1. il programma propone la **prima porta libera adatta**: tra due router preferisce le porte seriali (la dorsale), negli altri casi quelle in rame;
2. nella finestra *Collega con un cavo* si può scegliere il **tipo di cavo** — *Automatico* (con il cavo che verrebbe scelto tra parentesi) o uno preciso — e le **porte** di ciascun lato; scegliendo fibra o seriale le porte proposte vengono adattate;
3. il collegamento viene rifiutato con un messaggio chiaro se non è valido: dispositivo collegato a se stesso, porta già occupata, porta non fisica, seriale tra porte non seriali, fibra su porte non Gigabit, rame su una porta seriale.

Il **cavo automatico** segue queste regole: seriale se una delle due porte è seriale; dritto tra
un dispositivo di livello 2 (switch, hub, AP) e uno di livello 3/terminale; incrociato tra due
dispositivi dello stesso gruppo.

**Il collegamento seriale** è punto-punto con incapsulamento HDLC: non usa l'ARP (c'è un solo
vicino) e i frame nell'ispettore mostrano HDLC invece di Ethernet. `clock rate` ed
`encapsulation hdlc|ppp` sono accettati sulle porte seriali.

Un collegamento è *up* quando entrambe le porte sono accese. Eliminando un cavo, o spegnendo
una porta, si cancellano anche le voci della tabella MAC che puntavano a quella porta; eliminando
un cavo spariscono anche i frame in viaggio su di esso.

---

## 5. Come funziona il motore di simulazione

Il motore (`npt-core`) è un **simulatore a eventi discreti** completamente indipendente
dall'interfaccia grafica.

### 5.1 Il modello

La rete (`Network`) contiene:

- **dispositivi** (`Device`): tipo, nome, posizione, interfacce e tutta la configurazione (rotte, VLAN, pool DHCP, ACL, NAT, RIP, Wi-Fi, IPv6, …) più uno **stato di esecuzione** (`RuntimeState`) che *non* viene salvato: tabella ARP, tabella MAC, neighbor cache IPv6, pacchetti in attesa di ARP/ND, rotte RIP imparate, contatori ACL, traduzioni NAT, stato del client DHCP, offerte DHCP riservate, associazione Wi-Fi;
- **collegamenti** (`Link`): due estremità (dispositivo + porta) e il tipo di cavo;
- **note** di testo;
- i **frame in volo** (`in_flight`), il **tick** corrente, il registro degli **eventi**, i **ping** e le **risoluzioni DNS** in corso.

### 5.2 Il tempo a tick

Il tempo avanza a **tick**. A ogni `step()`:

1. tutti i frame in volo arrivano al dispositivo all'altra estremità del cavo (o della radio);
2. ogni dispositivo elabora il frame secondo il suo tipo (hub, switch, AP, router, host) e può generare nuovi frame, che partiranno al tick successivo;
3. le richieste ARP/ND senza risposta da più di **12 tick** vengono abbandonate e il pacchetto in attesa viene scartato;
4. se la rete è **inattiva** (nessun frame in volo e nessun pacchetto in attesa) le operazioni rimaste senza risposta vengono chiuse: i ping diventano *Request timed out*, le risoluzioni DNS falliscono per timeout, i client DHCP bloccati passano ad APIPA.

In **tempo reale** il motore esegue `run_until_idle()`: tick dopo tick finché la rete torna
inattiva, con un limite di sicurezza di 5000 tick.

**Protezioni.** Il motore non può bloccarsi anche con topologie sbagliate:

- lo **Spanning Tree** (§6.2) blocca le porte ridondanti tra switch, quindi anelli e cavi doppi non creano tempeste di broadcast;
- ogni frame conta i dispositivi di livello 2 che attraversa: oltre **32** viene scartato ("gira in un anello di livello 2"). Questo ferma gli anelli che lo Spanning Tree non può bloccare, ad esempio tra soli hub;
- se in un tick ci sono più di **20 000** frame in viaggio, il traffico viene fermato con un evento *Fallito* che spiega il motivo;
- il registro conserva al massimo **50 000** eventi (i più vecchi vengono scartati) e ogni router al massimo **4096** traduzioni NAT dinamiche. In **simulazione** è l'interfaccia a chiamare
`step()` a ogni passo dell'animazione, interpolando la posizione delle buste tra i due estremi
del cavo.

### 5.3 Convergenza "di sfondo"

Prima di ogni comando (CLI, prompt, PDU in tempo reale) la rete esegue `converge()`, che:

- ricalcola lo **Spanning Tree** e toglie dalle tabelle MAC le voci di porte non più operative (lo stesso avviene all'inizio di ogni tick);
- ricalcola le **associazioni Wi-Fi** (ogni client si associa all'AP più vicino, a portata, con SSID e chiave uguali; se l'associazione cambia e il client usa il DHCP, parte una richiesta DHCP);
- controlla se è cambiata la **configurazione RIP** (calcolando una firma di configurazione, indirizzi e stato delle interfacce dei router RIP): se sì, azzera le rotte imparate e fa ripartire gli aggiornamenti finché la rete converge.

In questo modo non servono timer periodici: la rete è sempre coerente con la configurazione.

### 5.4 Il registro degli eventi

Ogni passaggio significativo produce un `SimEvent` con tick, dispositivo, tipo (*Created, Sent,
Received, Dropped, Info, Success, Failure*), una spiegazione in italiano e una copia del frame.
È ciò che si vede nell'elenco eventi della simulazione; ogni scarto ha il suo motivo
(`Fa0/3 è spenta (shutdown)`, `nessuna rotta verso 10.0.0.5`, `TTL scaduto`,
`frame con tag VLAN 20 non ammesso sulla porta`, `pool DHCP 'LAN' esaurito`, …).

### 5.5 Le PDU

Le PDU sono strutture tipizzate, non byte grezzi:

```
Frame (Ethernet II / 802.1Q / HDLC)  — pdu_id, MAC sorgente/destinazione, tag VLAN
 ├─ ARP          (request / reply)
 ├─ IPv4         — sorgente, destinazione, TTL
 │   ├─ ICMP     (echo request/reply, unreachable, time exceeded, admin prohibited)
 │   └─ UDP      — porte
 │       ├─ DHCP (discover / offer / request / ack / nak, xid, yiaddr, giaddr, router, dns)
 │       ├─ DNS  (query / risposta, nome, indirizzo)
 │       └─ RIP  (versione, elenco reti con metrica)
 └─ IPv6         — sorgente, destinazione, hop limit
     └─ ICMPv6   (echo, unreachable, time exceeded, RS, RA con prefissi, NS, NA)
```

Il `pdu_id` resta lo stesso lungo tutto il percorso di un pacchetto, così l'ispettore può seguirlo.
Ogni frame sa descriversi in una riga (`summary()`) e scomporsi per livelli OSI (`layers()`).

### 5.6 Percorso di un pacchetto in un router

1. Il frame arriva su una porta: se è taggato, viene consegnato alla sottointerfaccia con quella VLAN.
2. Il MAC di destinazione deve essere quello dell'interfaccia (o broadcast/multicast).
3. **ACL in ingresso** dell'interfaccia: se blocca, il pacchetto è scartato e torna un ICMP *administratively prohibited*.
4. **NAT inbound** (interfaccia *outside*): se c'è una traduzione per l'indirizzo di destinazione, viene riscritto.
5. Se il pacchetto è per il router lo consuma (ping al router, RIP, DHCP, …), altrimenti lo inoltra:
6. **TTL**: se è ≤ 1 il pacchetto è scartato e torna un ICMP *Time Exceeded*; altrimenti viene decrementato.
7. **Ricerca della rotta** con *longest prefix match* (a parità di prefisso vince la distanza amministrativa minore); senza rotta → ICMP *Destination Unreachable*.
8. **NAT outbound** (da *inside* a *outside*): traduzione dell'indirizzo sorgente (e della porta con il PAT).
9. **ACL in uscita** dell'interfaccia scelta.
10. Incapsulamento verso il next hop: ARP se serve (il pacchetto aspetta in coda), nessun ARP sulle seriali.

Gli errori ICMP non vengono mai generati in risposta ad altri errori ICMP.

---

## 6. Protocolli simulati, uno per uno

### 6.1 Livello 1 e 2: hub, switch, Ethernet

- **Hub**: ripete il frame su tutte le altre porte attive (un unico dominio di collisione/broadcast).
- **Switch**: impara il MAC sorgente nella tabella `(VLAN, MAC) → porta`; se la destinazione è nota inoltra solo su quella porta (e filtra se è la stessa porta d'ingresso), altrimenti — o per broadcast e multicast — fa **flooding** su tutte le porte della stessa VLAN.
- **MAC multicast** calcolati come da standard: `01:00:5e:…` per IPv4, `33:33:…` per IPv6.
- Quando una porta va giù (spenta o scollegata) le voci della tabella MAC che puntavano a lei vengono cancellate, come sugli switch reali.

### 6.2 Spanning Tree (semplificato)

Se switch, hub e access point sono collegati da più percorsi (un triangolo di switch, due cavi
tra gli stessi switch), senza protezione i broadcast girerebbero all'infinito moltiplicandosi.
NPT easy calcola automaticamente un unico albero per tutte le VLAN, come il CST di IEEE 802.1D:

- **root bridge**: lo switch con il bridge ID più basso (il MAC più basso, a parità di priorità);
- ogni altro bridge raggiunge la radice per il percorso con meno salti; a parità vince il vicino con bridge ID più basso, poi la porta con numero più basso;
- ogni collegamento che chiuderebbe un anello viene **bloccato** sulla porta dello switch più lontano dalla radice: la porta non riceve, non inoltra e non impara MAC (evento "bloccata dallo Spanning Tree"), e sull'area di lavoro la sua spia diventa **arancione**;
- quando la topologia cambia (cavo aggiunto o tolto, porta spenta) l'albero viene ricalcolato subito e le tabelle MAC ripartono da zero: togliendo un collegamento attivo, una porta bloccata passa a inoltrare.

Non ci sono BPDU né timer (la convergenza è istantanea) e i comandi `spanning-tree` della CLI
sono accettati senza effetto. Gli anelli di soli hub non hanno porte bloccabili: li ferma il
limite di 32 dispositivi di livello 2 per frame (§5.2).

### 6.3 VLAN e trunk 802.1Q

- Database VLAN per switch (la VLAN 1 `default` esiste sempre e non si elimina).
- **Porte access**: appartengono a una VLAN; frame senza tag. Se la VLAN di accesso non esiste nel database, i frame vengono scartati.
- **Porte trunk**: trasportano più VLAN con il tag 802.1Q; **VLAN nativa** senza tag; **allowed list** (`all`, `none`, elenco, `add`, `remove`, `except`). I frame di una VLAN non ammessa sono scartati.
- **SVI** (`interface vlan N`): interfaccia di gestione dello switch, *up* se esiste la VLAN e almeno una porta attiva la trasporta; risponde al ping.
- **Router-on-a-stick**: sottointerfacce `g0/0.N` con `encapsulation dot1Q N`; il router smista i frame taggati sulla sottointerfaccia giusta e instrada tra le VLAN.
- **VLAN nativa sul router**: `encapsulation dot1Q N native` fa viaggiare la VLAN N senza tag. I frame senza tag che arrivano sulla porta fisica vanno alla sottointerfaccia nativa; se non ce n'è una e la porta fisica non ha indirizzo, vanno alla sottointerfaccia della VLAN 1. Così funziona anche il caso tipico della VLAN 1 nativa sul trunk.
- I numeri di VLAN sono controllati ovunque (1-4094): `vlan`, `interface vlan`, `encapsulation dot1Q`, `switchport access|trunk native vlan`.
- `show vlan brief`, `show interfaces trunk`, `show mac address-table`.

### 6.4 ARP

Richiesta in broadcast "chi ha questo IP?", risposta unicast, aggiornamento della cache ARP di
entrambi. I pacchetti IP aspettano in coda la risoluzione; dopo 12 tick senza risposta vengono
scartati. Il router risponde all'ARP anche per gli indirizzi globali del NAT statico e dei pool
sull'interfaccia outside. Cache visibile con `arp -a` / `show arp`, svuotabile con `arp -d` /
`clear arp-cache`.

### 6.5 IPv4 e routing

- Indirizzi validati: niente indirizzo di rete o di broadcast della subnet, niente 0.0.0.0, multicast o /0; due interfacce dello stesso router non possono stare su subnet sovrapposte.
- La **tabella di routing** è calcolata al volo: reti **connesse** (`C`) e indirizzi **locali** (`L`), rotte **statiche** (`S`, se il next hop è raggiungibile su una rete connessa), rotte **RIP** (`R`, con metrica), **default gateway** dei terminali (`S*`).
- **Distanza amministrativa**: connesse 0, statiche 1, RIP 120.
- **Longest prefix match**.
- TTL iniziale 128 per i terminali e 255 per i router; un loop di routing termina con *TTL exceeded*.
- Un pacchetto per uno dei propri indirizzi (ping a se stessi, un server che usa se stesso come DNS) viene consegnato internamente, senza passare dal cavo.

### 6.6 ICMP, ping e traceroute

- Echo request/reply, *Destination Unreachable* (nessuna rotta), *Time Exceeded* (TTL), *Administratively Prohibited* (bloccato da ACL, codice 13).
- **Ping**: dai PC (`ping`, 4 pacchetti, `-n N`, `-t`) e dalla CLI (5 pacchetti, simboli `!`, `.`, `U`, percentuale di successo).
- **Traceroute**: un probe per TTL crescente fino alla destinazione (massimo 30 salti), con l'indirizzo di chi risponde a ogni salto.

### 6.7 DHCP

- **Server** su un Server (scheda Servizi) o su un **Router** (`ip dhcp pool`). Ogni pool ha rete, default router, DNS, IP iniziale e numero massimo di utenti; il router supporta gli **indirizzi esclusi** (`ip dhcp excluded-address`).
- Scambio completo **DISCOVER → OFFER → REQUEST → ACK** (o **NAK**), con identificativo di transazione (xid). L'indirizzo offerto resta **riservato** finché il client non conferma, così due client contemporanei non ricevono lo stesso indirizzo. Con due server, quello non scelto dal client libera subito l'indirizzo offerto.
- Un pool con rete /31 o /32 non ha indirizzi da assegnare.
- **Relay** con `ip helper-address` sull'interfaccia del router: le richieste in broadcast diventano unicast verso il server, con il *giaddr* che indica da quale rete arrivano; le risposte tornano al client.
- **APIPA**: se nessun server risponde il client si assegna un indirizzo `169.254.x.y/16` nell'intervallo valido 169.254.1.0–169.254.254.255, diverso per ogni MAC (e `ipconfig` lo segnala).
- `ipconfig /renew` e `/release`, `show ip dhcp binding`, `show ip dhcp pool`.

### 6.8 DNS

Server DNS (sul Server) con record A. I terminali con un server DNS configurato risolvono i
nomi con `nslookup` e possono usare i nomi in `ping` e `tracert`; anche router e switch li usano
con `ip name-server`. Errori distinti: *dominio inesistente*, *timeout del server*, servizio spento.

### 6.9 RIP v1 e v2

- `router rip` con `network` (classful), `version 1|2`, `passive-interface`, `[no] auto-summary`, `redistribute static`, `redistribute connected` (annuncia anche le reti connesse non coperte dai `network`), `default-information originate`.
- **Versione predefinita**: invia v1 e accetta v1 e v2; con `version 2` invia e accetta solo v2 (un aggiornamento di versione diversa viene ignorato, e l'evento lo dice).
- Aggiornamenti come **RIP Response** in multicast `224.0.0.9`, UDP 520, TTL 1, con hop count (16 = infinito).
- **Split horizon**: una rotta non si annuncia sull'interfaccia da cui è stata imparata.
- **Auto-summary** (sempre in RIPv1): al confine di una rete classful si annuncia la rete intera.
- **Triggered update**: un router che impara una rotta nuova o migliore annuncia subito ai vicini; in simulazione si vedono le buste rosse propagarsi finché la rete converge.
- Il mittente deve essere nella stessa subnet dell'interfaccia di ricezione.
- `show ip protocols`, `show ip rip database`, `show ip route`, `clear ip route *` (riconvergenza).

### 6.10 ACL

- **Standard** (1–99, 1300–1999, o con nome): filtrano sull'indirizzo sorgente.
- **Estese** (100–199, 2000–2699, o con nome): protocollo `ip | icmp | udp | tcp` (accettati anche `gre`, `ospf`, `eigrp`, `esp`, `ahp` e i numeri 0–255, ma nel simulatore non c'è quel traffico), sorgente e destinazione, porte con `eq | neq | lt | gt | range`, tipi ICMP (`echo`, `echo-reply`, `unreachable`, `time-exceeded`, `redirect`, `source-quench`, `parameter-problem`, `timestamp-request`, …, o un numero), `established` e `log` accettati.
- Indirizzi con **wildcard mask**, `host A`, `any`. Nomi delle porte come in Packet Tracer: `echo, discard, daytime, chargen, ftp-data, ftp, ssh, telnet, smtp, time, nameserver, whois, tacacs, domain, bootps, bootpc, tftp, gopher, finger, www, hostname, pop2, pop3, sunrpc, ident, nntp, ntp, netbios-ns, netbios-dgm, netbios-ss, snmp, snmptrap, xdmcp, bgp, irc, dnsix, mobile-ip, https, isakmp, exec, biff, login, who, cmd, syslog, lpd, talk, rip, uucp, klogin, kshell`.
- **Errori spiegati**: se manca il protocollo (`access-list 110 deny 192.168.1.2 …`) il `^` va sotto l'indirizzo e compare un esempio corretto; se manca la wildcard, se un'ACL standard riceve anche la destinazione, se la porta non esiste, il messaggio dice cosa scrivere. Una **subnet mask scritta al posto della wildcard** (`192.168.1.0 255.255.255.0`) viene accettata come in IOS, ma con un avviso che indica la wildcard giusta (`0.0.0.255`); lo stesso per `255.255.255.255` (equivale ad `any`).
- `remark` per i commenti.
- **Numeri di sequenza** come in IOS: le regole senza numero si aggiungono in fondo (ultimo numero + 10); `5 deny …` inserisce la regola prima della 10; `no 20` elimina la regola 20 (errore se non esiste); `no permit …` elimina la regola uguale; un numero già usato viene rifiutato. `show access-lists` e la `running-config` mostrano i numeri veri, e i contatori restano legati alla propria regola anche dopo una cancellazione.
- Valutazione in ordine di sequenza, prima corrispondenza vince, **deny any implicito** alla fine. Come in IOS, un'ACL applicata ma non definita, oppure vuota (o con soli `remark`), lascia passare tutto.
- `ip access-list standard|extended N` con un numero accetta solo numeri del tipo giusto (1-99/1300-1999 standard, 100-199/2000-2699 estese).
- Applicazione con `ip access-group NOME in|out` (avviso se l'ACL non esiste ancora); **contatori** delle corrispondenze per regola (`show access-lists [NOME]`, azzerabili con `clear access-list counters`); `show ip interface NOME` mostra quali ACL sono applicate in ingresso e in uscita.

### 6.11 NAT e PAT

- Interfacce marcate `ip nat inside` / `ip nat outside`.
- **NAT statico**: `ip nat inside source static LOCALE GLOBALE` — traduzione 1:1 in entrambe le direzioni (permette anche il ping dall'esterno verso l'host interno).
- **NAT dinamico**: `ip nat pool NOME INIZIO FINE netmask M` + `ip nat inside source list ACL pool NOME`; lo stesso host riusa il suo indirizzo, altrimenti prende il primo libero.
- **PAT (overload)**: `... list ACL interface IF overload` oppure `... pool NOME overload` (il nome dell'interfaccia si può scrivere anche staccato, `g 0/1`); tiene la stessa porta (o identificatore ICMP) se libera, altrimenti la prima libera da 1024 in su; se le porte sono esaurite il pacchetto viene scartato con un messaggio chiaro.
- Le traduzioni dinamiche non scadono a tempo: un router ne conserva al massimo 4096 (le più vecchie vengono eliminate).
- Tabella delle traduzioni attive, `show ip nat translations`, `show ip nat statistics`, `clear ip nat translation *`.

### 6.12 IPv6

- **Link-local** `fe80::/64` derivato dal MAC con **EUI-64** (o impostato a mano con `link-local`).
- Indirizzi globali statici, con `eui-64`, o automatici con **SLAAC**.
- Gli indirizzi **link-local** valgono solo sul proprio link: ogni dispositivo ricorda da quale interfaccia ha sentito ogni vicino link-local e gli risponde da lì (ad esempio il ping al link-local del gateway da una LAN qualsiasi del router); i router non instradano mai pacchetti con sorgente o destinazione link-local.
- `ipv6 unicast-routing` per far inoltrare i router; rotte statiche IPv6 (con next hop globale, oppure interfaccia + next hop link-local); gateway IPv6 nei terminali.
- **Neighbor Discovery**: Neighbor Solicitation al multicast *solicited-node*, Neighbor Advertisement, neighbor cache (`show ipv6 neighbors`).
- **SLAAC**: il terminale invia una Router Solicitation, il router risponde con un Router Advertisement con i suoi prefissi /64; il terminale si costruisce l'indirizzo con EUI-64 e usa il router come gateway.
- ICMPv6 echo, unreachable, time exceeded; ping e traceroute IPv6 da PC e da CLI.
- `show ipv6 interface brief`, `show ipv6 route`.

### 6.13 Wi-Fi

- Ogni access point offre una rete (SSID, *Aperta* o *WPA2-PSK*, canale); ogni client (laptop, smartphone) ha la configurazione della rete a cui collegarsi.
- **Associazione automatica** all'AP più vicino entro la portata (320 unità della griglia, il cerchio azzurro), con SSID e chiave corrispondenti e radio accese. Spostando i dispositivi le associazioni si aggiornano.
- L'AP fa da **bridge** tra la radio e la porta cablata, con una tabella dei client wireless e una tabella MAC sul lato cavo: broadcast su cavo e radio, unicast al client giusto, filtraggio se la destinazione è dallo stesso lato.
- Lo smartphone usa il DHCP per default e chiede l'indirizzo appena si associa.

---

## 7. Riga di comando IOS (router e switch)

### 7.1 Funzionalità generali

- **Abbreviazioni** univoche ovunque: `conf t`, `int g0/0`, `sh ip int br`, `no sh`.
- **Help contestuale** con `?`, come in Packet Tracer: risponde appena si preme `?` (senza Invio) e poi lascia scritta la riga per continuare. `?` da solo elenca i comandi della modalità; dopo uno spazio elenca le parole che possono seguire (`access-list ?`, `access-list 110 deny ?`, `access-list 110 deny tcp any any eq ?`, `ip access-group 110 ?`, `show ip ?`, `interface ?`, `ip route ?`, …, con `<cr>` quando il comando è completo); attaccato a una parola elenca i comandi che iniziano così (`sh?`). Descrizioni in italiano.
- **Tab** completa la parola che si sta scrivendo (`conf` → `configure`, `int g0/` → `int GigabitEthernet0/`).
- **`help`** in ogni modalità: spiega come usare `?` e Tab, dice in che modalità ci si trova ed elenca i comandi disponibili.
- **`no`** davanti a un comando lo annulla.
- **`do`** esegue i comandi della modalità privilegiata dalle modalità di configurazione.
- I comandi globali funzionano anche nelle sottomodalità (come su IOS).
- `exit` risale di un livello, `end` torna alla modalità privilegiata.
- **Filtri** sui comandi `show`: `| include TESTO`, `| exclude TESTO`, `| begin TESTO`, `| section TESTO` (es. `show running-config | include access`).
- Messaggi d'errore IOS: il segno **`^` sotto la parola sbagliata** con `% Invalid input detected at '^' marker.`, `% Incomplete command.`, `% Ambiguous command`. Sotto, un **suggerimento in italiano** quando il comando esiste ma in un'altra modalità: `access-list` in modalità utente dice di digitare `enable` e `configure terminal`; `shutdown` in configurazione globale dice di entrare in un'interfaccia; `show` in configurazione propone `do show`; `ip access-group` fuori dall'interfaccia, `permit`/`deny` fuori da un'ACL, `network` fuori da `router rip`, `vlan` su un router, `switchport` su un router, `ip address` su una porta di switch, …; `acl` propone `access-list`.

### 7.2 Modalità e prompt

| Modalità | Prompt | Come si entra |
|----------|--------|---------------|
| Utente | `Router0>` | all'apertura |
| Privilegiata | `Router0#` | `enable` (con password se c'è `enable secret`) |
| Configurazione | `Router0(config)#` | `configure terminal` |
| Interfaccia | `(config-if)#`, `(config-subif)#`, `(config-if-range)#` | `interface …`, `interface range …` |
| VLAN | `(config-vlan)#` | `vlan N` |
| Pool DHCP | `(dhcp-config)#` | `ip dhcp pool NOME` |
| RIP | `(config-router)#` | `router rip` |
| ACL con nome | `(config-std-nacl)#`, `(config-ext-nacl)#` | `ip access-list standard|extended NOME` |
| Linea | `(config-line)#` | `line …` |

### 7.3 Modalità utente e privilegiata

| Comando | Effetto |
|---------|---------|
| `enable`, `disable`, `exit`, `logout` | cambio di modalità / chiusura sessione |
| `ping IP\|nome` | 5 echo ICMP (IPv4 o IPv6) con `!` `.` `U` e percentuale |
| `traceroute IP\|nome` | percorso salto per salto |
| `show …` | vedi §7.7 |
| `copy running-config startup-config`, `write [memory]` | conferma del salvataggio (la configurazione è sempre quella in uso) |
| `write terminal` | mostra la configurazione |
| `erase startup-config`, `write erase` | risposta di IOS, con la nota che in NPT easy la configurazione si salva nel file `.npt` |
| `help` | come usare l'help, modalità attuale e comandi disponibili |
| `terminal length N`, `clock set …`, `undebug all` | accettati |
| `debug …` | risponde di usare la modalità Simulazione |
| `dir` | contenuto (simulato) della flash |
| `telnet`, `ssh`, `connect` | rispondono che le connessioni remote non sono simulate |
| `reload` | azzera le tabelle dinamiche del dispositivo e riconverge |
| `clear mac address-table`, `clear arp-cache`, `clear ip arp` | svuota le tabelle |
| `clear ip nat translation *` | svuota le traduzioni NAT |
| `clear ip route *` | fa riconvergere RIP |
| `clear access-list counters` | azzera i contatori ACL |

### 7.4 Configurazione globale

| Comando | Effetto |
|---------|---------|
| `hostname NOME` | rinomina (il nome deve essere unico nella rete) |
| `enable secret PW` / `enable password PW` | password per `enable` |
| `banner motd #testo#` | messaggio mostrato all'apertura della console (accetta anche la forma `^C testo ^C` scritta da `show running-config`) |
| `interface NOME` / `interface range fa0/1 - 10, fa0/20` | entra nella configurazione di una o più interfacce; crea sottointerfacce e SVI; `no interface` le elimina (e se si era nella configurazione d'interfaccia si torna a `(config)#`) |
| `vlan 10` / `vlan 10,20-30` (switch) | crea VLAN ed entra in `config-vlan` (`name NOME`, `no name`); `no vlan` le elimina (la 1 no) |
| `ip route RETE MASCHERA NEXTHOP` | rotta statica |
| `ip default-gateway IP` (switch) | gateway per la SVI di gestione |
| `ip name-server IP` | server DNS del dispositivo |
| `ip dhcp pool NOME` → `[no] network RETE MASCHERA`, `[no] default-router IP`, `[no] dns-server IP` | pool DHCP |
| `ip dhcp excluded-address INIZIO [FINE]` | indirizzi da non assegnare |
| `router rip` → `version`, `network`, `passive-interface`, `[no] auto-summary`, `redistribute static|connected`, `default-information originate` | RIP |
| `access-list N permit\|deny\|remark …` | ACL numerata |
| `ip access-list standard\|extended NOME` → `[N] permit\|deny\|remark …`, `no N` | ACL con nome, con numeri di sequenza |
| `ip nat pool NOME INIZIO FINE netmask M` (o `prefix-length N`) | pool NAT |
| `ip nat inside source static LOCALE GLOBALE` | NAT statico |
| `ip nat inside source list ACL pool NOME\|interface IF [overload]` | NAT dinamico / PAT |
| `ipv6 unicast-routing` | inoltro IPv6 |
| `ipv6 route PREFISSO [interfaccia] [next-hop]` | rotta statica IPv6 |
| `line console 0` / `line vty 0 4` → `password`, `login [local]`, `transport input …`, `exec-timeout`, `logging synchronous`, `access-class`, `privilege level`, `history size`, … | accettati |

### 7.5 Configurazione di interfaccia

| Comando | Effetto |
|---------|---------|
| `[no] shutdown` | spegne / accende la porta |
| `description TESTO` | descrizione |
| `ip address IP MASCHERA` (anche `/nn`) | indirizzo IPv4 (con controllo di validità e sovrapposizione) |
| `ip address dhcp` | indirizzo dal DHCP |
| `ip helper-address IP` | relay DHCP |
| `ip access-group ACL in\|out` | applica un'ACL (`no ip access-group` senza argomenti le toglie entrambe; avviso se l'ACL non esiste ancora) |
| `ip nat inside\|outside` | lato NAT |
| `ipv6 address X::Y/64 [eui-64]` | indirizzo IPv6 globale |
| `ipv6 address FE80::1 link-local` | link-local manuale |
| `[no] ipv6 address autoconfig` | SLAAC |
| `ipv6 enable` | solo link-local |
| `encapsulation dot1Q N [native]` (sottointerfacce) | VLAN della sottointerfaccia (`native` = senza tag); `no encapsulation dot1Q` la toglie |
| `encapsulation hdlc\|ppp`, `clock rate N` (seriali) | accettati sulle porte seriali |
| `switchport mode access\|trunk` | modalità della porta |
| `switchport access vlan N` | VLAN di accesso |
| `switchport trunk native vlan N` | VLAN nativa |
| `switchport trunk allowed vlan all\|none\|LISTA\|add\|remove\|except LISTA` | VLAN ammesse sul trunk (le parole chiave valgono anche in maiuscolo) |

### 7.6 Comandi accettati senza effetto

Per poter incollare configurazioni scritte per apparati reali (e gli esercizi pensati per Packet
Tracer), molti comandi sono accettati ma non simulati:

- **globali**: `service …`, `username …`, `spanning-tree …` (lo Spanning Tree è automatico, §6.2), `cdp …`, `aaa …`, `boot …`, `clock …`, `config-register`, `crypto …` (es. `crypto key generate rsa`), `license …`, `logging …`, `login …`, `mac-address-table …`, `ntp …`, `privilege …`, `security …`, `secure …`, `snmp-server …`, `tacacs-server …`, `radius-server …`, `vtp …`; `ip routing`, `ip domain-lookup`, `ip domain-name`, `ip host`, `ip ssh`, `ip http`, `ip classless`, `ip cef`, `ip forward-protocol`, `ip default-network`, `ip tcp`, `ip ftp`, `ip subnet-zero`;
- **interfaccia**: `speed`, `duplex`, `bandwidth`, `delay`, `mtu`, `mac-address`, `arp`, `keepalive`, `standby` (HSRP), `channel-group`, `storm-control`, `spanning-tree portfast`, `cdp`, `mdix`, `negotiation`, `load-interval`, `ip proxy-arp`, `ip mtu`, `ip ospf …`, `ip split-horizon`, `ip summary-address`, `ip redirects`, `ip unreachables`, `ip directed-broadcast`, `switchport nonegotiate`, `switchport port-security …`, `switchport voice vlan`, `switchport host` (= access);
- **altre modalità**: `distance`, `timers`, `maximum-paths` (RIP), `state`, `shutdown` (VLAN), `option`, `lease`, `domain-name` (pool DHCP).

`router ospf|eigrp|bgp` e `show ip ospf|eigrp|bgp` rispondono che il protocollo non è ancora disponibile.

### 7.7 Comandi `show`

| Comando | Mostra |
|---------|--------|
| `show running-config` / `startup-config` | configurazione completa in formato IOS |
| `show running-config interface NOME` | configurazione di una sola interfaccia |
| `show version` | modello e informazioni del dispositivo |
| `show history` | comandi digitati |
| `show ip interface brief` | interfacce, IP, stato e protocollo |
| `show ip interface [NOME]` | dettagli IP: indirizzo, helper, **ACL in ingresso e in uscita**, lato NAT |
| `show interfaces [NOME]` / `show interfaces trunk` | dettaglio porte / trunk con VLAN ammesse e attive |
| `show ip route [connected\|static\|rip]` | tabella di routing con codici e legenda (o solo un tipo di rotte) |
| `show ip protocols` | configurazione RIP in uso |
| `show ip rip database` | rotte RIP |
| `show access-lists [N]` / `show ip access-lists [N]` | ACL con contatori (tutte o una sola) |
| `show ip nat translations` / `statistics` | NAT |
| `show ip dhcp binding` / `pool` | lease e pool DHCP |
| `show arp` / `show ip arp` | cache ARP |
| `show mac address-table` | tabella MAC per VLAN |
| `show vlan [brief]` | database VLAN e porte |
| `show cdp neighbors` | vicini collegati via cavo (dispositivo, porta locale, porta remota) |
| `show ipv6 interface brief`, `show ipv6 route`, `show ipv6 neighbors` | IPv6 |
| `show interfaces status` / `switchport` (switch) | stato, VLAN e tipo di ogni porta / modalità access o trunk, VLAN di accesso e nativa |
| `show spanning-tree` (switch) | bridge ID e ruolo/stato (FWD o BLK) delle porte attive |
| `show protocols`, `show controllers` | stato delle interfacce e indirizzi / hardware e cavo delle seriali |
| `show clock`, `show flash`, `show users`, `show privilege`, `show hosts`, `show terminal`, `show sessions`, `show vtp status` | informazioni di servizio, come in IOS |

---

## 8. Prompt dei comandi dei terminali

Nella scheda *Desktop → Prompt dei comandi* di PC, laptop, server e smartphone (`help` o `?`
per l'elenco):

| Comando | Effetto |
|---------|---------|
| `ipconfig` | per ogni scheda: stato Wi-Fi o del cavo, link-local IPv6, indirizzi IPv6, IPv4, maschera, gateway (IPv4 e IPv6); segnala l'indirizzo APIPA |
| `ipconfig /all` | in più MAC, DHCP abilitato, server DNS |
| `ipconfig /renew` | richiede un indirizzo al DHCP (e attende l'esito) |
| `ipconfig /release` | rilascia l'indirizzo |
| `ping IP\|nome [-n N] [-t]` | 4 echo (o N, fino a 50; `-t` = 20), IPv4 o IPv6, con statistiche finali e messaggi distinti per *host non raggiungibile*, *TTL scaduto*, *richiesta scaduta* |
| `tracert IP\|nome` | percorso fino a 30 salti |
| `arp -a` / `arp -d` | mostra / svuota la cache ARP |
| `nslookup NOME` | interroga il server DNS |
| `cls` | pulisce lo schermo |

La scheda di rete usata è la prima operativa (cavo collegato o Wi-Fi associato).

---

## 9. Reti di esempio

Incorporate nel programma (**File → Esempi**) e presenti nella cartella `esempi/`:

| File | Contenuto |
|------|-----------|
| `due-lan-un-router.npt` | Due LAN con switch e PC collegate da un router: routing tra subnet |
| `rip-tre-router.npt` | Tre router uniti da dorsali seriali con RIPv2 |
| `nat-pat.npt` | Rete interna che esce verso "Internet" con NAT/PAT |
| `wifi.npt` | Access point, laptop e smartphone con DHCP |
| `ipv6.npt` | Rete IPv6 con indirizzi automatici SLAAC |

Gli esempi sono generati dal codice: `cargo run -p npt-core --example crea_esempio` li
ricostruisce configurando i dispositivi con gli stessi comandi IOS della CLI.

---

## 10. Formato dei file `.npt`

Un progetto è un file **JSON** leggibile:

```json
{
  "format": "netpacket",
  "version": 2,
  "network": {
    "devices": { "0": { "id": 0, "kind": "Router", "name": "Router0", "pos": [480.0, 120.0],
                        "interfaces": [ { "name": "GigabitEthernet0/0", "mac": [2,78,0,0,0,1],
                                          "ip": { "addr": "192.168.1.1", "prefix": 24 }, "enabled": true, "link": 0, … } ],
                        … } },
    "links": { "0": { "id": 0, "a": { "device": 0, "iface": 0 }, "b": { … }, "cable": "CopperStraight" } },
    "notes": [ { "pos": [100.0, 50.0], "text": "…" } ]
  }
}
```

- Si salva solo la **configurazione** (dispositivi, posizioni, interfacce, rotte, VLAN, DHCP, DNS, RIP, ACL, NAT, IPv6, Wi-Fi, cavi, note), non lo stato dinamico (tabelle ARP/MAC, traduzioni, pacchetti), che si ricostruisce all'apertura.
- Il campo `format` deve essere `netpacket`; un file con `version` più recente di quella supportata viene rifiutato con un messaggio. I campi aggiunti nelle versioni successive hanno valori predefiniti, quindi i file vecchi si aprono ancora (anche quelli della serie 0.x).
- All'apertura il file viene **controllato**: i cavi che puntano a dispositivi o porte inesistenti (o due cavi sulla stessa porta) vengono rimossi, i riferimenti porta↔cavo vengono ricostruiti, e i contatori di identificativi e MAC vengono portati oltre quelli già usati, così i nuovi dispositivi non sovrascrivono quelli esistenti. Una sottointerfaccia con una porta madre non valida rende il file non apribile, con un messaggio "file danneggiato".

---

## 11. Com'è composto il software

### 11.1 Visione d'insieme

```
                ┌───────────────────────────── npt-app (egui/eframe) ─────────────────────────────┐
 desktop  ──►   │ main.rs ─► NptApp (app.rs) ─┬─ canvas.rs   palette + area di lavoro               │
 web      ──►   │ lib.rs::start_web           ├─ side.rs     pannello Dettagli / Simulazione / PDU  │
 android  ──►   │ lib.rs::android_main        ├─ devwin.rs   finestre Config / CLI / Desktop / Serv.│
                │                             ├─ icons.rs    icone vettoriali                       │
                │                             └─ platform.rs file e schermo intero per piattaforma  │
                └───────────────────────────────────────┬──────────────────────────────────────────┘
                                                        │ usa solo l'API pubblica
                ┌───────────────────────────── npt-core (senza GUI) ──────────────────────────────┐
                │ sim.rs  Network: tick, cavi, inoltro L2/L3, ARP, ICMP, DHCP, DNS, salvataggio    │
                │ device.rs  dispositivi, interfacce, configurazione, tabelle di routing          │
                │ packet.rs  PDU      addr.rs  MAC/IPv4/IPv6     rip.rs  acl.rs  nat.rs  ipv6.rs   │
                │ wifi.rs   cli.rs + clihelp.rs (IOS)   hostcmd.rs (prompt PC)    tests.rs         │
                └─────────────────────────────────────────────────────────────────────────────────┘
```

È un **workspace Cargo** con due crate. Il motore non sa nulla della grafica: l'interfaccia lo
usa come una libreria, e i test lo provano senza aprire finestre. La CLI IOS e il prompt dei PC
stanno nel motore, così i moduli grafici possono generare comandi IOS ed eseguirli come farebbe
l'utente.

### 11.2 `npt-core` — il motore

Dipendenze: solo `serde` e `serde_json` (per il salvataggio).

| Modulo | Righe | Contenuto |
|--------|------:|-----------|
| `lib.rs` | 21 | Esporta i moduli e i tipi principali (`Network`, `Device`, `Interface`, `Link`, `Mac`, `Ipv4Cidr`, …). |
| `addr.rs` | 275 | `Mac` (broadcast, multicast IPv4/IPv6, EUI-64, link-local, formato `xxxx.xxxx.xxxx`), `Ipv4Cidr` e `Ipv6Cidr` (rete, broadcast, maschera, `contains`, parsing), rete classful, wildcard e subnet mask, multicast solicited-node, gruppo RIP. |
| `device.rs` | 1001 | `DeviceKind` (porte, modelli, capacità), `Interface` (fisica, sottointerfaccia, SVI, wireless; IP, IPv6, ACL, NAT, DHCP client, helper, switchport), `SwitchPort` (access/trunk, tag in ingresso e uscita), configurazioni (`RipConfig`, `WifiConfig`, `DhcpPool`, rotte statiche IPv4/IPv6), `RuntimeState`, calcolo di **tabelle di routing** e *lookup* IPv4/IPv6, nomi abbreviati delle interfacce, elenchi di VLAN. |
| `sim.rs` | 1602 | `Network`: aggiunta/rimozione dispositivi, collegamenti e scelta del cavo, stato delle porte, **ciclo a tick** con le protezioni anti-tempesta, invio fisico, hub, switch e VLAN, smistamento su sottointerfacce (anche nativa), ricezione L3, ARP, invio e inoltro IP, ACL, errori ICMP, ping, traceroute, DHCP client/server/relay, DNS client/server, eventi, **salvataggio JSON** e controllo dei file aperti, validazione degli indirizzi. |
| `stp.rs` | 97 | Spanning Tree semplificato: bridge ID, calcolo dell'albero, porte bloccate, `port_blocked`. |
| `packet.rs` | 512 | Tipi delle PDU (Frame, ARP, IPv4, ICMP, UDP, DHCP, DNS, RIP, IPv6, ICMPv6), costanti di ethertype e porte, `summary()` e scomposizione per **livelli OSI**. |
| `rip.rs` | 190 | RIP: firma della configurazione, invio aggiornamenti con split horizon e auto-summary, ricezione e aggiornamento delle rotte, triggered update. |
| `acl.rs` | 551 | ACL: corrispondenza indirizzo/wildcard, porte e tipi ICMP, regole con numero di sequenza (inserimento ordinato, cancellazione), valutazione con deny implicito, parsing delle regole IOS, testo delle regole per `show`. |
| `nat.rs` | 198 | NAT: configurazione (statico, pool, regole), traduzioni inside→outside e outside→inside, PAT con scelta della porta, proxy ARP degli indirizzi globali. |
| `ipv6.rs` | 345 | IPv6: invio e inoltro, Neighbor Discovery, Router Solicitation/Advertisement, SLAAC, ICMPv6 echo ed errori, ping6 e traceroute6. |
| `wifi.rs` | 142 | Wi-Fi: scelta dell'AP migliore, associazioni, trasmissione radio, bridge dell'access point. |
| `cli.rs` | 2354 | CLI IOS: `CliSession` (modalità, cronologia), prompt, abbreviazioni, errori con il segno `^` e suggerimenti per modalità, filtri `\|`, tutti i comandi di configurazione e `show`, generazione della `running-config`. |
| `clihelp.rs` | 1013 | Albero dei comandi per l'help contestuale (`?`) e il completamento con Tab: comandi di ogni modalità e parole successive (ACL, `ip`, `show`, interfacce, RIP, linee, …). |
| `hostcmd.rs` | 225 | Prompt dei terminali: `ipconfig`, `ping`, `tracert`, `arp`, `nslookup`. |
| `tests.rs` | 1244 | Test di integrazione del motore (§13). |
| `examples/crea_esempio.rs` | 162 | Genera le reti di `esempi/`. |

**API principale** di `Network` usata dall'interfaccia:
`add_device`, `remove_device`, `connect` / `connect_with` / `connect_auto`, `disconnect`,
`port_status`, `port_blocked`, `step`, `run_until_idle`, `converge`, `refresh`, `reset_runtime`, `ping` /
`ping_ttl`, `traceroute`, `dhcp_request`, `dhcp_release`, `dns_resolve`, `to_json` / `from_json`;
per i comandi testuali `CliSession::execute` e `hostcmd::run_host_command`.

### 11.3 `npt-app` — l'interfaccia

Dipendenze: `eframe`/`egui` 0.37 (renderer `wgpu` su desktop, `glow` OpenGL ES su Android e
WebGL sul web), `rfd` per le finestre di dialogo dei file; sul web `wasm-bindgen`, `web-sys`,
`js-sys`; su Android `winit` (NativeActivity) e `android_logger`.

| Modulo | Righe | Contenuto |
|--------|------:|-----------|
| `main.rs` | 41 | Avvio desktop: finestra 1280×800 (minimo 900×600), apertura del file passato come argomento, variabile `NPT_APRI`. |
| `lib.rs` | 90 | Esempi incorporati (`include_str!`), tema chiaro, avvio **web** (`start_web`, collegato al canvas `npt_canvas` di `index.html`) e **Android** (`android_main`, cartella dei progetti nella memoria interna). |
| `app.rs` | 774 | `NptApp`: stato dell'applicazione (rete, strumento, selezione, modalità, zoom/pan, finestre aperte, PDU, file corrente), menu, barra di stato, scorciatoie, conferma delle modifiche non salvate, eliminazione sicura di dispositivi e note, cambio di modalità, invio delle PDU, animazione della simulazione, colori dei protocolli, finestre *Guida rapida* e *Informazioni*. |
| `canvas.rs` | 642 | Palette (a sinistra o in basso su telefono in verticale), area di lavoro: griglia, zoom, pan, note, copertura Wi-Fi, cavi (con il fulmine del seriale), spie delle porte, buste animate, dispositivi, tooltip, clic secondo lo strumento, finestra *Collega con un cavo*. |
| `side.rs` | 390 | Pannello laterale: *Dettagli* (dispositivo, cavo, nota e tabelle), *Simulazione* (controlli, legenda, eventi, ispettore OSI), *PDU*. |
| `devwin.rs` | 1507 | Finestre dei dispositivi: *Config* con tutte le sezioni e il registro dei comandi IOS equivalenti, *CLI*, *Desktop* (Configurazione IP, Prompt), *Servizi* (DHCP, DNS), console con cronologia. |
| `icons.rs` | 141 | Icone vettoriali originali di ogni dispositivo e simbolo del Wi-Fi, disegnati con il painter di egui. |
| `platform.rs` | 169 | Apri/salva per piattaforma (dialoghi nativi, selettore e download nel browser, memoria interna su Android), avviso alla pagina web delle modifiche non salvate, schermo intero. |

### 11.4 Altre cartelle

| Cartella / file | Contenuto |
|-----------------|-----------|
| `esempi/` | Le reti di esempio `.npt`. |
| `web/` | `index.html` (canvas, schermata di caricamento, pulsante *Installa l'app*, avviso prima di chiudere con modifiche non salvate), `manifest.webmanifest` (PWA a schermo intero), `sw.js` (service worker: prima la rete senza cache HTTP, poi la cache se offline; mette in cache solo risposte valide), icone. |
| `android/` | `AndroidManifest.xml` (NativeActivity senza codice Java, schermo intero, tutte le rotazioni) e icone `mipmap`. |
| `assets/` | Icona SVG/ICO e file `.desktop` per Linux. |
| `scripts/` | `build-web.sh`, `deploy-vercel.sh`, `build-android.sh`, `build-macos.sh`. |
| `.github/workflows/build.yml` | CI: test, build di tutte le piattaforme, pubblicazione della web app su GitHub Pages, release automatica sui tag. |

---

## 12. Compilazione e piattaforme

Il programma non richiede software esterno per funzionare: è un solo eseguibile
(su web un file `.wasm`, su Android un `.apk`). Gli strumenti sotto servono solo per **compilarlo**.

| Piattaforma | Come si compila | Risultato |
|-------------|-----------------|-----------|
| Linux | `cargo build --release -p npt-app` | `target/release/npt-app` |
| Windows | su Windows: `cargo build --release -p npt-app`; da Linux: `rustup target add x86_64-pc-windows-gnu` + mingw-w64, poi `cargo build --release -p npt-app --target x86_64-pc-windows-gnu` | `npt-app.exe` (senza finestra di console) |
| macOS | su un Mac: `./scripts/build-macos.sh` (Xcode Command Line Tools) | `dist/NPT easy.app` (universale Apple Silicon + Intel) e `dist/npt-easy-macos.zip` |
| Web (PWA) | `./scripts/build-web.sh` (target `wasm32-unknown-unknown` + `wasm-bindgen-cli` della stessa versione del `Cargo.lock`; `wasm-opt` facoltativo) | `dist/web/` da pubblicare su un qualsiasi server statico (HTTPS); `./scripts/deploy-vercel.sh` la ricompila e la pubblica su Vercel |
| Android | `./scripts/build-android.sh` (Android SDK + NDK, JDK, `cargo-ndk`) | `dist/npt-easy.apk` → `adb install -r dist/npt-easy.apk` |

Su Linux servono le librerie di sviluppo di `xkbcommon`, `wayland` e `gtk3` (per le finestre di
dialogo dei file).

**Dettagli degli script**

- `build-web.sh`: compila la libreria per WebAssembly (senza `strip`, che serve a wasm-bindgen), genera i binding JS, ottimizza con `wasm-opt` se presente, copia pagina, manifest e icone, e scrive nel service worker una versione unica, così gli aggiornamenti invalidano la cache. Prova in locale: `python3 -m http.server 8080 --directory dist/web`.
- `build-android.sh`: compila la libreria nativa per `arm64-v8a`, `armeabi-v7a` e `x86_64` (`ABIS="x86_64"` per una build veloce per l'emulatore), impacchetta con `aapt2`, allinea con `zipalign` e firma. Con le variabili `ANDROID_KEYSTORE_B64` (keystore in base64), `ANDROID_KEYSTORE_PASSWORD` e `ANDROID_KEY_ALIAS` usa una **chiave di rilascio stabile**, così ogni nuova versione si installa sopra la precedente senza perdere i progetti salvati; senza, usa la chiave di debug di Android (creata se manca) e gli aggiornamenti richiedono di disinstallare l'app. minSdk 26, targetSdk 35; il *version code* deriva dalla versione in `npt-app/Cargo.toml` (2.1.0 → 20100).
- `deploy-vercel.sh`: esegue `build-web.sh` e pubblica `dist/web` sul progetto Vercel `easy-npt` (https://easy-npt.vercel.app). Serve la CLI di Vercel (`npm i -g vercel`) con l'accesso fatto (`vercel login`); con `--anteprima` crea solo un indirizzo di prova invece di aggiornare il sito. La cartella contiene anche `vercel.json`, che evita la cache lunga su service worker, `index.html`, `npt_app.js` e `.wasm`, così gli aggiornamenti arrivano subito. Il `vercel.json` nella cartella principale del repository disattiva invece i deploy automatici di Vercel a ogni push: costruirebbero la cartella del sorgente, senza la web app, e il sito risponderebbe 404 fino al deploy successivo con lo script.
- `build-macos.sh`: compila per Apple Silicon e Intel, unisce con `lipo`, crea l'icona `.icns`, l'`Info.plist` e firma "ad hoc".

**Web app**: si installa dal pulsante *Installa l'app* (Chrome, Edge, Android) o da
*Condividi → Aggiungi a Home* (iPhone/iPad); installata si apre **a schermo intero** e funziona
anche offline. Sul web si usa il renderer WebGL (glow) perché quello predefinito chiede texture
da 8192 px e non parte sui telefoni la cui GPU ne permette solo 4096.

**CI** (`.github/workflows/build.yml`): a ogni push su `main`, tag `v*` e pull request esegue i
test del motore e, se passano, compila tutte le piattaforme; i file si scaricano dalla sezione
*Artifacts* dell'esecuzione:

| File | Contenuto |
|------|-----------|
| `npt-easy-linux-x86_64.tar.gz` | eseguibile Linux (compilato su Ubuntu 22.04, così parte anche su distribuzioni con glibc meno recente), icona e file `.desktop` |
| `npt-easy-windows-x86_64.exe` | eseguibile Windows |
| `npt-easy-macos.zip` | `NPT easy.app` universale |
| `npt-easy-web.zip` | la web app da pubblicare su un server statico |
| `npt-easy-android.apk` | l'app Android |

Su `main` la web app viene pubblicata su **GitHub Pages** (attivare Pages → "GitHub Actions"
nelle impostazioni del repository).

**Release.** Per pubblicare una versione:

1. aggiornare `version` in `npt-app/Cargo.toml` e `npt-core/Cargo.toml`;
2. creare e caricare il tag corrispondente: `git tag v2.1.0 && git push origin v2.1.0`;
3. il workflow controlla che il tag corrisponda alla versione, compila tutto e crea la **release su GitHub** con i cinque file allegati e le note generate dai commit.

Per firmare l'APK con una chiave stabile, aggiungere ai *secret* del repository
`ANDROID_KEYSTORE_B64`, `ANDROID_KEYSTORE_PASSWORD` e `ANDROID_KEY_ALIAS`.

Note: l'APK e l'app macOS sono firmati solo "ad hoc"/debug; per Play Store e App Store
servono le chiavi dello sviluppatore. Su macOS il primo avvio va autorizzato con
tasto destro → *Apri*.

---

## 13. Test

```bash
cargo test -p npt-core
```

Il motore ha **56 test** (52 di integrazione in `tests.rs`, più quelli di `addr.rs` e `acl.rs`)
che costruiscono reti vere e verificano il comportamento end-to-end:

- **base**: nomi unici, ping nella stessa LAN attraverso lo switch, host inesistente (timeout), subnet diversa senza gateway, hub che ripete i frame;
- **routing**: router tra due subnet, interfacce del router spente all'avvio, `shutdown` che interrompe il percorso, rotte statiche tra due router, loop di routing che termina con TTL scaduto, traceroute salto per salto;
- **switching**: tabella MAC ripulita alla disconnessione, VLAN che isolano i broadcast, porta access in VLAN inesistente, router-on-a-stick, allowed list del trunk, SVI che risponde al ping;
- **servizi**: DHCP dal server sulla stessa LAN, APIPA senza server, relay con `ip helper-address`, pool del router con esclusioni, DNS e ping per nome;
- **CLI**: configurazione con abbreviazioni, errori e help, segno `^` e suggerimenti (anche per le ACL scritte male e la subnet mask al posto della wildcard), help contestuale e completamento con Tab, filtri `| include` e nuovi `show`, comandi di Packet Tracer accettati, `enable secret` e banner, router-on-a-stick e VLAN da CLI, `interface range` e pool DHCP, rotta statica e traceroute, comandi del prompt dei PC;
- **WAN e protocolli avanzati**: dorsale seriale automatica tra router, traffico seriale senza ARP, convergenza RIPv2 su tre router, versione RIP diversa ignorata, ACL standard e ACL estesa con nome, PAT sull'interfaccia outside, NAT statico con ping in ingresso, NAT dinamico con pool, IPv6 statico e SLAAC attraverso un router;
- **robustezza** (aggiunti nella 2.0): Spanning Tree su cavi paralleli e triangolo di switch, tempesta tra hub fermata, `no interface` con indici sempre validi e niente sotto-sottointerfacce, VLAN fuori intervallo rifiutate, numeri di sequenza delle ACL e ACL vuote, router-on-a-stick con VLAN 1 nativa, ping al proprio indirizzo, file `.npt` danneggiati riparati o rifiutati;
- **salvataggio**: salva e ricarica senza perdite.

---

## 14. Strumenti per lo sviluppo

- **`NPT_APRI`**: all'avvio apre le finestre dei dispositivi indicati, utile per provare l'interfaccia.
  `NPT_APRI=Router0@cli,PC0@prompt cargo run -p npt-app -- esempi/due-lan-un-router.npt`
  Schede: `config`, `cli`, `desktop`, `ip`, `prompt`, `servizi`.
- **Rigenerare gli esempi**: `cargo run -p npt-core --example crea_esempio`.
- **Profilo release**: `opt-level = 3`, LTO *thin*, simboli rimossi.
- Su Android i log dell'app hanno il tag `npt-easy` (`adb logcat -s npt-easy`).

---

## 15. Limiti noti

- Il livello 4 simula ICMP e UDP; il TCP non viaggia ancora sulla rete, quindi le regole ACL `tcp` sono accettate ma non trovano traffico.
- RIP non ha timer periodici: riconverge quando cambia la configurazione o lo stato delle interfacce (vedi §5.3). In RIPv1 viene annunciato il prefisso reale anche dentro una rete classful (in un vero RIPv1 la maschera non viaggia).
- Lo Spanning Tree è semplificato: un solo albero per tutte le VLAN, nessuna BPDU, nessuna priorità configurabile, nessun PVST/RSTP (§6.2).
- Le traduzioni NAT dinamiche non scadono a tempo (si tengono le 4096 più recenti).
- OSPF, EIGRP, BGP, EtherChannel, port-security, `ip nat outside source` non sono ancora disponibili.
- L'eseguibile Windows non ha ancora un'icona propria.
- `enable secret` è salvata in chiaro nel file (non è supportata la forma cifrata `enable secret 5 …`).
- I tempi mostrati da `ping` e `tracert` sono simbolici (`<1 ms`): il simulatore misura i tick, non i millisecondi.
- La portata Wi-Fi è un cerchio fisso; non ci sono interferenze né differenze tra canali.

---

## 16. Roadmap

1. ~~Base: dispositivi, cavi, IP, ARP, ICMP, switch, hub, router con rotte statiche~~
2. ~~CLI IOS, VLAN, trunk, router-on-a-stick, DHCP (+relay), DNS, traceroute, finestre dispositivo~~
3. ~~Routing dinamico: RIP v2~~
4. ~~ACL standard ed estese, NAT/PAT~~
5. ~~Wireless (access point, laptop Wi-Fi, smartphone), IPv6, cavi seriali/fibra~~
6. ~~CLI più vicina a Packet Tracer (2.1): errori con `^` e suggerimenti, help contestuale per parola, Tab, `help`, filtri `|`, nuovi `show` e comandi accettati, ACL con errori spiegati~~
