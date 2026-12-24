// One browser and one loopback WebTransport host. Separate UDP sockets keep
// the two directions unambiguous. QUIC, prediction and snapshots stay real.
import { createSocket } from "node:dgram";
import { once } from "node:events";

export async function connect(host, delayMs) {
  const url = new URL(host);
  if (!["localhost", "127.0.0.1"].includes(url.hostname) || url.protocol !== "https:" || !url.port) {
    throw new Error("hosted needs an HTTPS loopback URL with an explicit port");
  }
  if (!delayMs) return { url: host, close() {} };
  const downstream = createSocket("udp4");
  const upstream = createSocket("udp4");
  const pending = new Set();
  const defer = (fn) => {
    const timer = setTimeout(() => {
      pending.delete(timer);
      fn();
    }, delayMs);
    pending.add(timer);
  };
  const close = () => {
    for (const timer of pending) clearTimeout(timer);
    downstream.close();
    upstream.close();
  };
  try {
    downstream.bind(0, "127.0.0.1");
    await once(downstream, "listening");
    upstream.connect(Number(url.port), "127.0.0.1");
    await once(upstream, "connect");
    let client;
    downstream.on("message", (packet, peer) => {
      client ??= peer.port;
      if (client === peer.port) defer(() => upstream.send(packet));
    });
    upstream.on("message", (packet) => {
      if (client) defer(() => downstream.send(packet, client, "127.0.0.1"));
    });
    url.hostname = "127.0.0.1";
    url.port = downstream.address().port;
    return { url: url.href, close };
  } catch (error) {
    close();
    throw error;
  }
}
