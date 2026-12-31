// The browser version on a phone or tablet. The same light page the app shows to a
// phone, only that no app is behind it: there are the maps to look at, a demo
// battle, and the way to the real thing.

import { render } from "preact";
import { signal } from "@preact/signals";
import "./phone.css";
import { line } from "../remote";
import { snapshot, start } from "../store";
import { broken, connection } from "../web/host";
import { APP_PAGE } from "../web/Connect";
import { startAwake } from "./awake";
import { followWhole } from "./live";
import { coveredBelow } from "./map";
import { PhoneApp, startDemo } from "./PhoneApp";

const closed = signal(false);

function Hello() {
  if (closed.value || snapshot.value?.demo) return null;
  const old = connection.value === "broken";
  return (
    <aside class="hello" style={{ bottom: `${coveredBelow.value + 10}px` }}>
      <button class="x" aria-label="Close" onClick={() => (closed.value = true)}>×</button>
      <h1>Your battle, live right here</h1>
      <p>Start the free app on the PC you play War Thunder on, click the phone at its top right and scan the code. Nothing to install here.</p>
      {old && <p class="old" title={broken.value}>The demo needs a newer browser than this one.</p>}
      <div>
        {!old && <button class="wide" onClick={startDemo}>Watch a demo battle</button>}
        <a href={APP_PAGE} target="_blank" rel="noopener">Get the app</a>
      </div>
    </aside>
  );
}

line.value = "on";
start(followWhole);
startAwake();
render(<PhoneApp><Hello /></PhoneApp>, document.getElementById("app")!);
