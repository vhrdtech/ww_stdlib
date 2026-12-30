---
level: advanced
---

# Being a USB network adapter

A device on USB can also appear to the computer as a network adapter. The computer then reaches the device at an IP
address: a browser opens its start page, and a program or a web app uses its WireWeaver API without a USB library.
The `ww_usb_net` crate holds everything about this that does not depend on the board. It gives each unit its
addresses, answers DHCP, serves the page, decides who may reach the API, and serves the API over WebSocket and UDP.

The crate is `no_std` and needs no allocator. The feature `ww_device` adds the servers, which run on an
`embassy-net` stack. Without that feature the crate is sans-IO and has no dependency on a network stack.

```toml
[dependencies]
ww_usb_net = { git = "https://github.com/vhrdtech/ww_stdlib", features = ["ww_device"] }
```

## What the computer sees

The adapter and the computer share a network of two addresses, `10.x.y.1` for the device and `10.x.y.2` for the
computer. `Addresses::from_uid` calculates `x` and `y` from the unique ID of the chip. A unit therefore keeps its
address after every reset, and two units on one computer almost always get different networks.

The computer needs no configuration. It asks for an address over DHCP, and the device answers with
the one address it has to give. The answer names no router and no DNS server, so the default route and the name
resolution of the computer stay as they were.

| Port | Service |
|---|---|
| TCP 80, `/` | The start page, with the name of the product and links to its app and documentation |
| TCP 80, `/ww` | The WireWeaver API over WebSocket |
| UDP 9000 | The WireWeaver API over UDP |

## Who may reach the API

The API drives hardware, so a web page that the user happens to visit must not reach it. Browsers let any page open a
WebSocket to any address. They do not let a page choose the `Host` and `Origin` headers, so the device decides by
these two.

| Header | Accepted | Otherwise |
|---|---|---|
| `Host`, for the page and the WebSocket | The address of the device, or `localhost`, `127.0.0.1`, or `[::1]` with any port | 403 |
| `Origin`, for the WebSocket | The page that the device served itself, or the web app at `https://scopewright.vhrd.tech` | 403 |
| No `Origin` | Accepted, because the client is not a browser | |

The check of `Host` stops DNS rebinding. In that attack, a page changes the DNS answer for its own name to the address
of the device. The browser then sends the name of that page as `Host`, and the device refuses it. The `localhost`
names are there for an SSH port forward.

Over UDP, the device listens only to the address it gave to the computer. A web page cannot send UDP datagrams.

These rules keep web pages out, not programs. A program on the computer can open the network API in the same way as it
can open the USB device.

## Lost datagrams

Nothing is sent again over UDP. A client sees a lost datagram as follows:

- A call times out when its request or its answer is lost. The client cannot tell which: the device may have done the
  work. Repeat a read, or a write that may be done twice. Before you repeat any other call, read the state back.
- A lost event of a stream is missing. A stream with a session tells the client how many events are missing.
- An answer longer than one datagram is lost when one of its datagrams is.

The device counts the datagrams of the client that did not arrive (`udp_lost`). Use the WebSocket where every call has
to arrive.

## Two clients at once

One client on USB and one client on the network can use the device at the same time. The network has room for one
client, over either WebSocket or UDP:

- A second WebSocket gets the answer 503 while the API has a network client.
- A UDP client that starts a session from a new port takes over from the UDP client before it. This lets a restarted
  program connect again at once.
- A network client that takes no data for 250 ms is dropped, so that it does not hold up the USB client.
- A client that disconnects makes room for the next one at once. This also holds between WebSocket and UDP.
- A client that is silent for the **peer timeout** (`LinkConfig::peer_timeout`) is dropped. The default is 10 seconds, and a connected client
  sends a ping every 3 seconds. A client that starts no session within the same time is dropped too.

Both clients see the same device. For a property, the last write wins. A stream belongs to the client that opened it,
until that client closes it or its link goes down. The firmware keeps this rule with an `Owner` for each stream:

```rust
use ww_usb_net::owner::Owner;

let mut log: Owner<Client> = Owner::new();
if log.allows(client) {
    // serve the request, then tell whether the stream is open now
    log.settle(client, true);
}
// the link of a client went down: true when the stream was its own
let was_open = log.release(client);
```

## Holding a level from the network

A program can hold a level of the API, such as a power supply output, so that the device brings it to a safe state when
the program is gone. [When the host goes away](../advanced/lifecycle.md) explains how. The network client can do this
when the firmware turns on the feature `lifecycle` and gives the API server its table of holds:

```rust
let mut server = api::server(link_config, medium, hub, sockets.api, &addresses, state, buffers).with_lifecycle(&HOLDS);
server.on_device_start(start, &mut backend).await;
```

Give the same table to the USB server. Call `on_device_start` and `on_going_down` on one of the servers only.

A hold belongs to the program and not to its connection, so two times count separately:

- **The hold time** decides when the outputs go to their safe state. It runs with or without a connection, and the
  peer timeout does not extend it.
- The peer timeout decides when the place of a silent client is free for the next one.

A program that loses its connection keeps its hold if it connects again within the hold time. How soon it can connect
depends on how the old connection ended:

- After a disconnect, or after the computer closed the WebSocket, the place is free at once.
- A UDP client takes over from the UDP client before it, even while that one holds a level. The hold stays open for its
  hold time, and only the program that took it can continue it.
- A WebSocket that ends without a word, for example because the cable was pulled from a device with its own supply,
  keeps the place until the peer timeout. The program then gets the answer 503. The same is true for a WebSocket after
  a silent UDP client. If the program must continue its hold in this case, choose a `peer_timeout` shorter than the
  hold time, but longer than the 3 seconds between two pings.

### Arming a level instead

A device whose levels programs arm through the trait `Arming` uses the feature `arming` and its table `Arms`.
[Arming a level](../advanced/arming.md) explains the trait. The rest is the same as for holds, and what this section
says about connections and times is true for both:

```rust
let mut server = api::server(link_config, medium, hub, sockets.api, &addresses, state, buffers).with_arming(&ARMS);
server.on_device_start(start, &mut backend).await;
```

A computer that takes no more data could block the server in the middle of a message, and the safe values would wait.
The server therefore gives up a message after 250 ms (`SEND_LIMIT`) and lets go of the client. Choose another time with
`with_send_limit`. The time adds to the one that the safe values take.

## Adding it to a firmware

The firmware brings the USB class, such as `cdc_ncm` of `embassy-usb`, and the tasks:

1. Calculate the `Addresses` from the chip ID. Give `host_mac` to the USB class and `device_mac` to the network
   device.
2. Create the `embassy-net` stack with `stack_config` and `StackResources<SOCKETS>`.
3. Open the sockets with `Buffers::sockets`.
4. Start one task with `dhcp` and `HTTP_SOCKETS` tasks with `http`. Each `http` task takes the `Page` of the product.
5. Create the API server with `api::server`, and run it in the event loop beside the USB server.

All of this runs on one executor, because the tasks share a `Hub` that is not `Sync`.

`Buffers` and `ApiBuffers` hold most of the memory, and their const parameters set the sizes. Both contain only zeros
at first. Put them in a `ConstStaticCell`, and they take no flash, never pass through the stack, and can live in a RAM
region that the startup code only clears. `Metadata` is separate because it does not start as zeros.

Every error and every dropped packet has a counter. [`ww_counters`](ww_counters.md) shows how to read them.

## Try an app that is not published

The start page loads the web app from `https://scopewright.vhrd.tech`. To test a build of the app on a device before it
is published, build dev firmware with `WW_DEV_APP_SITE` set to the server that has it, for example
`WW_DEV_APP_SITE=http://10.1.2.2:8000 cargo build`. The value is the scheme, the host, and the port, without a path. It
replaces the site in the page, in its content security policy, and in the check of the WebSocket's `Origin`.

The server must allow the page's origin with cross-origin resource sharing (CORS) headers. In Chromium, open the page
with `/?here`, or it redirects to the site.

Whoever serves that site controls the device through its API. A release build therefore stops with an error while the
variable is set.

## Where to go next

- [Being an I2C or SPI slave](bus_slave.md) describes the other device-side helper of this library.
- [`ww_counters`](ww_counters.md) explains the counters that the servers increment.
