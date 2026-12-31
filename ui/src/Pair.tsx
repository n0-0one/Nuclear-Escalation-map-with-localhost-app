// Shown on another device that has not been let in yet: type in the code from the app.

import { useState } from "preact/hooks";
import "./pair.css";
import { pair } from "./remote";

export function Pair() {
  const [code, setCode] = useState("");
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const send = async (digits: string) => {
    setBusy(true);
    setProblem(await pair(digits));
    setBusy(false);
  };
  return (
    <form class="pair" onSubmit={(e) => (e.preventDefault(), send(code))}>
      <h1>Connect to your PC</h1>
      <p>Scan the QR code again: in the app on your PC, click the phone at the top right. Or type in the six digits shown next to it.</p>
      <input
        inputMode="numeric" autoComplete="one-time-code" placeholder="000000" aria-label="Code" value={code} disabled={busy}
        onInput={(e) => {
          const digits = (e.target as HTMLInputElement).value.replace(/\D/g, "").slice(0, 6);
          setCode(digits);
          setProblem(null);
          if (digits.length === 6) send(digits);
        }}
      />
      <button type="submit" disabled={busy || code.length < 6}>{busy ? "Connecting…" : "Connect"}</button>
      {problem && <p class="problem">{problem}</p>}
    </form>
  );
}
