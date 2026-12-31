// "On your phone": switches the page for phones and tablets on, shows the QR
// code and says step by step what to do. Also opens the app in a browser tab.

import { signal } from "@preact/signals";
import { useEffect, useState } from "preact/hooks";
import { command, isDesktop, isWeb, onWindows, shell } from "../transport";
import { APP_PAGE } from "../web/Connect";
import { Icon } from "./shared";

interface Address { ip: string; name: string; url: string; qr: [number, string] }
interface Device { name: string; ip: string; here: boolean }
interface Status { open: boolean; port: number; key: string; code: string; addresses: Address[]; devices: Device[]; hint: string | null }

export const shareOpen = signal(false);
const status = signal<Status | null>(null);
const busy = signal(false);
const problem = signal("");
/** A phone is looking at the map right now. */
export const phoneHere = signal(false);

const soon = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
async function ask(what: "status" | "open" | "close" | "forget") {
  if (what !== "status") busy.value = true;
  try {
    status.value = await command<Status>(`share_${what}`).catch(async (error) => {
      if (isDesktop || what === "status") throw error;
      // in a browser tab the page's own line is cut while the port is opened anew
      await soon(700);
      return command<Status>("share_status");
    });
    phoneHere.value = status.value.devices.some((d) => d.here && d.name !== "Computer");
    problem.value = "";
  } catch (error) {
    if (what !== "status") problem.value = String((error as Error).message ?? error);
  }
  if (what !== "status") busy.value = false;
}
/** Knows from the start whether phones may connect, and keeps an eye on who does. */
export function watchShare() {
  ask("status");
  setInterval(() => (status.peek()?.open || shareOpen.peek()) && ask("status"), 8000);
}

/** The code as people read it out: 123 456. */
const spaced = (code: string) => `${code.slice(0, 3)} ${code.slice(3)}`;

function Code({ address }: { address: Address }) {
  const [size, path] = address.qr;
  return (
    <svg class="qr" viewBox={`-3 -3 ${size + 6} ${size + 6}`} shape-rendering="crispEdges" role="img" aria-label="QR code for your phone">
      <rect x="-3" y="-3" width={size + 6} height={size + 6} fill="#fff" />
      <path d={path} fill="#000" />
    </svg>
  );
}

export function ShareDialog() {
  const [chosen, choose] = useState(0);
  const [waited, setWaited] = useState(0);
  const shown = shareOpen.value, s = status.value;
  useEffect(() => {
    if (!shown || isWeb) return;
    setWaited(0);
    ask("status");
    const timer = setInterval(() => (ask("status"), setWaited((n) => n + 1.5)), 1500);
    return () => clearInterval(timer);
  }, [shown, s?.open]);
  if (!shown) return null;
  const close = () => (shareOpen.value = false);
  const address = s?.addresses[Math.min(chosen, s.addresses.length - 1)];
  const here = s?.devices.filter((d) => d.here) ?? [];
  return (
    <div class="scrim" onClick={(e) => e.target === e.currentTarget && close()}>
      <div class="dialog share material" role="dialog" aria-label="On your phone">
        <header>
          <h2>On your phone or tablet</h2>
          <button class="tool plain" onClick={close} aria-label="Close">{Icon.close}</button>
        </header>
        <div class="dialog-body">
          {isWeb ? (
            <>
              <p class="lead">Your phone or tablet can show this battle too, next to your screen. A web page is not allowed to let other devices in, so that needs the app. It is free and brings this same map along.</p>
              <a class="primary wide" href={APP_PAGE} target="_blank" rel="noopener">Get the app</a>
            </>
          ) : !s?.open ? (
            <>
              <p class="lead">The live map next to your screen: on an iPhone, iPad or Android device. Nothing to install there.</p>
              <button class="primary wide" disabled={busy.value} onClick={() => ask("open")}>{busy.value ? "Opening…" : "Connect a phone"}</button>
              <p class="hint">{onWindows && "Windows asks once whether \"Windows Command Processor\" may make a change: that is the app's entry in the firewall, so answer Yes. "}Only devices in your own Wi-Fi that you show the code to can connect.</p>
            </>
          ) : !address ? (
            <p class="lead">This PC is not in a network right now. Connect it to the same router as your phone, by Wi-Fi or by cable.</p>
          ) : (
            <>
              <div class="connect">
                <Code address={address} />
                <ol>
                  <li>Put your phone in <b>the same Wi-Fi</b> as this PC.</li>
                  <li>Open the phone's <b>camera</b> and point it at the code.</li>
                  <li>Tap the link that appears. Done.</li>
                </ol>
              </div>
              <p class={`people ${here.length ? "on" : ""}`}>
                <i />
                {here.length ? `Connected: ${here.map((d) => d.name).join(", ")}` : "Waiting for your phone…"}
              </p>
              <div class="group">
                <div class="row-info">
                  <span>
                    <b>No camera at hand?</b>
                    <small>Open <u>{address.ip}:{s.port}</u> in the phone's browser and type in <u>{spaced(s.code)}</u></small>
                  </span>
                </div>
              </div>
              {s.addresses.length > 1 && (
                <>
                  <h3>This PC is in {s.addresses.length} networks. If the first code does not work, try the next one</h3>
                  <div class="seg small">
                    {s.addresses.map((a, i) => <button key={a.ip} class={address === a ? "on" : ""} title={a.name} onClick={() => choose(i)}>{a.ip}</button>)}
                  </div>
                </>
              )}
              {s.hint && <p class="hint strong">{s.hint}</p>}
              {!here.length && waited > 45 && (
                <ul class="help">
                  <li>Is the phone really in the same Wi-Fi? Mobile data and a router's guest network do not work.</li>
                  <li>A VPN on the phone or on this PC gets in the way: switch it off for a moment.</li>
                  <li>Some routers keep devices apart ("client isolation" or "AP isolation"): that has to be off.</li>
                  {onWindows && <li>ESET, Norton, Kaspersky and the like have a firewall of their own: allow Nuclear Thunder Live there.</li>}
                </ul>
              )}
              <div class="buttons">
                <button disabled={busy.value} onClick={() => ask("close")}>Switch off</button>
                <button disabled={busy.value} title="Makes a new code: every phone has to scan it again" onClick={() => ask("forget")}>Disconnect all devices</button>
              </div>
              <p class="hint">It stays on until you switch it off: next time the phone finds the app by itself. Tip: add the page to the phone's home screen.</p>
            </>
          )}
          {isDesktop && (
            <>
              <h3>On this PC</h3>
              <div class="group">
                <div class="row-info">
                  <span>
                    <b>In a browser tab</b>
                    <small>The same map in your own browser, for example on a second screen.</small>
                  </span>
                  <button onClick={() => shell("open_in_browser").catch((e) => (problem.value = String(e.message ?? e)))}>Open</button>
                </div>
              </div>
            </>
          )}
          {problem.value && <p class="hint strong">{problem.value}</p>}
        </div>
      </div>
    </div>
  );
}
