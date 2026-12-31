// The card a visitor of the browser version sees first: one button that connects
// the page to the game, and plain words when the browser says no.

import { signal } from "@preact/signals";
import { command } from "../transport";
import { snapshot, view } from "../store";
import { broken, connect, connection } from "./host";

export const APP_PAGE = "https://github.com/n0-0one/Nuclear-Escalation-map-with-localhost-app/releases/latest";
const hidden = signal(false);
/** Phones and tablets have no game to connect to. */
const handheld = /iPhone|iPad|Android|Mobile/.test(navigator.userAgent) || (/Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints > 1);
const safari = /Safari\//.test(navigator.userAgent) && !/Chrome|Chromium|Edg/.test(navigator.userAgent);
const firefox = /Firefox\//.test(navigator.userAgent);

export function Connect() {
  const state = connection.value;
  if (state === "on" || state === "loading" || hidden.value || snapshot.value?.demo) return null;
  const v = view.value;
  const demo = <button onClick={() => command("demo_start", { level: v.level, variant: v.variant, era: v.era, team: v.team, speed: 1 })}>Watch a demo battle</button>;
  const app = <a class="link" href={APP_PAGE} target="_blank" rel="noopener">Get the app instead</a>;
  return (
    <div class="hello material">
      <button class="tool plain" aria-label="Close" onClick={() => (hidden.value = true)}>×</button>
      {state === "broken" ? (
        <>
          <h2>This browser cannot run it</h2>
          <p>{broken.value} Try a current Chrome, Edge or Firefox, or the app.</p>
          <div class="buttons">{app}</div>
        </>
      ) : handheld ? (
        <>
          <h2>On your phone</h2>
          <p>The live map gets its data from the PC that runs War Thunder. Start the app there, click the phone at the top right and scan the code: then the battle shows up here.</p>
          <div class="buttons">{demo}{app}</div>
        </>
      ) : safari ? (
        <>
          <h2>Safari does not allow this</h2>
          <p>It keeps every page from reading the game's map on the same computer. Chrome, Edge and Firefox allow it when you say yes, and the app always works.</p>
          <div class="buttons">{demo}{app}</div>
        </>
      ) : state === "refused" ? (
        <>
          <h2>Your browser keeps the page out</h2>
          <p>
            {firefox
              ? <>Click the icon left of the address, remove the blocked permission for this device, and load the page again.</>
              : <>Click the icon left of the address, switch on <b>Local network access</b> (or "Apps on device"), and load the page again.</>}
          </p>
          <div class="buttons"><button class="primary" onClick={() => location.reload()}>Load again</button>{demo}</div>
        </>
      ) : state === "waiting" ? (
        <>
          <h2>Waiting for War Thunder</h2>
          <p>Start the game on this computer and join a Nuclear Escalation battle. The map comes alive by itself; keep this page open.</p>
          <div class="buttons">{demo}</div>
        </>
      ) : (
        <>
          <h2>Live map, nothing to install</h2>
          <p>War Thunder has to run on this computer. Click Connect; your browser then asks whether this page may reach apps on this device: choose <b>Allow</b>.</p>
          <div class="buttons">
            <button class="primary" disabled={state === "asking"} onClick={connect}>{state === "asking" ? "Answer your browser's question…" : "Connect to War Thunder"}</button>
            {demo}
          </div>
          <small>The page only reads the map the game itself shows at 127.0.0.1:8111. Nothing leaves your computer.</small>
        </>
      )}
    </div>
  );
}
