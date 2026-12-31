// "Report a problem": the user says what went wrong, adds pictures if there are
// any, and gets one file with everything needed to find the cause. The file is
// made on this computer; only the user sends it.

import { signal } from "@preact/signals";
import { useEffect, useRef } from "preact/hooks";
import { recentProblems } from "../health";
import { prefs, snapshot } from "../store";
import { command, isDesktop, shell } from "../transport";
import { size } from "./format";
import { APP_VERSION } from "./Changelog";
import { Icon } from "./shared";

interface Shot { name: string; data: string; url: string; bytes: number }
interface Done {
  path: string; folder: string; name: string; bytes: number; files: string[]; left_out: number;
  /** The file itself (base64), where there is nobody else to save it. */
  data?: string;
}

export const reportOpen = signal(false);
const text = signal("");
const kind = signal("");
const shots = signal<Shot[]>([]);
const busy = signal(false);
const problem = signal("");
const done = signal<Done | null>(null);

const KINDS: [string, string][] = [
  ["battle", "The battle, side or BR bracket is wrong"],
  ["dead", "Destroyed targets are wrong or missing"],
  ["window", "The window is black, frozen or crashes"],
  ["phone", "My phone or tablet does not connect"],
  ["update", "Updating does not work"],
  ["slow", "The app or the game is slow"],
  ["other", "Something else"],
];
const MOST_SHOTS = 8, MOST_BYTES = 20e6;

export function openReport(why = "") {
  done.value = null;
  problem.value = "";
  if (why && !text.value) text.value = why;
  reportOpen.value = true;
}

async function addFiles(files: Iterable<File>) {
  for (const file of files) {
    if (!file.type.startsWith("image/")) continue;
    if (shots.value.length >= MOST_SHOTS || shots.value.reduce((n, s) => n + s.bytes, file.size) > MOST_BYTES) {
      problem.value = `Not more than ${MOST_SHOTS} pictures and ${size(MOST_BYTES)} together.`;
      return;
    }
    const url = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(reader.result as string);
      reader.onerror = () => reject(reader.error);
      reader.readAsDataURL(file);
    });
    shots.value = [...shots.value, { name: file.name, data: url.slice(url.indexOf(",") + 1), url, bytes: file.size }];
  }
}

/** What only the window knows about the computer. */
function page() {
  let graphics = "";
  try {
    const gl = document.createElement("canvas").getContext("webgl");
    const info = gl?.getExtension("WEBGL_debug_renderer_info");
    graphics = String(info ? gl!.getParameter(info.UNMASKED_RENDERER_WEBGL) : gl?.getParameter(gl.RENDERER) ?? "none");
  } catch {
    graphics = "unknown";
  }
  return {
    browser: navigator.userAgent, graphics, in: isDesktop ? "window" : "browser tab",
    window: [innerWidth, innerHeight, devicePixelRatio], screen: [screen.width, screen.height],
    memory_gb: (navigator as any).deviceMemory ?? null, prefs: prefs.peek(), problems: recentProblems(),
  };
}

async function save() {
  busy.value = true;
  problem.value = "";
  try {
    const about = { version: `${APP_VERSION} (browser version)` };
    const made = await command<Done>("report_save", { kind: kind.value, text: text.value, page: page(), about, pictures: shots.value.map(({ name, data }) => ({ name, data })) });
    if (made.data) {
      const link = document.createElement("a");
      link.href = URL.createObjectURL(await (await fetch(`data:application/zip;base64,${made.data}`)).blob());
      link.download = made.name;
      link.click();
      setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
    }
    done.value = made;
  } catch (error) {
    problem.value = `The report could not be made: ${(error as Error).message ?? error}`;
  }
  busy.value = false;
}

const title = () => {
  const what = KINDS.find(([id]) => id === kind.value)?.[1] ?? "";
  return `Problem: ${what && kind.value !== "other" ? what : text.value.split("\n")[0].slice(0, 80)}`;
};
function openForm() {
  const details = text.value || (KINDS.find(([id]) => id === kind.value)?.[1] ?? "");
  if (isDesktop) shell("open_report_form", { title: title(), details }).catch((e) => (problem.value = String(e.message ?? e)));
  else window.open(`https://github.com/n0-0one/Nuclear-Escalation-map-with-localhost-app/issues/new?template=problem.yml&title=${encodeURIComponent(title())}&what=${encodeURIComponent(details.slice(0, 1200))}`, "_blank", "noopener");
}

function Finished({ report }: { report: Done }) {
  return (
    <>
      <p class="lead">The report is ready. Two steps are left, and they are yours: nothing has been sent.</p>
      <ol class="steps">
        <li>
          <b>Open the form.</b> Your description is already in it. It needs a free GitHub account.
          <button class="primary" onClick={openForm}>Open the form on GitHub</button>
        </li>
        <li>
          <b>Drag the file into the form,</b> wait until it is uploaded, and press "Create".
          <span class="file">
            <span><b>{report.name}</b><small class="path">{report.folder} · {size(report.bytes)}</small></span>
            {isDesktop && <button onClick={() => shell("show_report", { path: report.path }).catch(() => {})}>Show the file</button>}
          </span>
        </li>
      </ol>
      {report.left_out > 0 && <p class="hint strong">{report.left_out} picture{report.left_out > 1 ? "s were" : " was"} too big and left out. You can add {report.left_out > 1 ? "them" : "it"} on GitHub directly.</p>}
      <p class="hint">No GitHub account? Send the file to the person you have the app from: everything needed is inside.</p>
    </>
  );
}

export function ReportDialog() {
  const input = useRef<HTMLInputElement>(null);
  const shown = reportOpen.value;
  useEffect(() => {
    if (!shown) return;
    const paste = (event: ClipboardEvent) => {
      const files = [...(event.clipboardData?.files ?? [])];
      if (files.some((f) => f.type.startsWith("image/"))) {
        event.preventDefault();
        addFiles(files);
      }
    };
    window.addEventListener("paste", paste);
    return () => window.removeEventListener("paste", paste);
  }, [shown]);
  if (!shown) return null;
  const close = () => {
    reportOpen.value = false;
    if (done.value) {
      text.value = kind.value = "";
      shots.value = [];
    }
  };
  const live = !!snapshot.value && snapshot.value.link !== "offline";
  return (
    <div class="scrim" onClick={(e) => e.target === e.currentTarget && !busy.value && close()}>
      <div
        class="dialog report material" role="dialog" aria-label="Report a problem"
        onDragOver={(e) => e.preventDefault()}
        onDrop={(e) => (e.preventDefault(), addFiles(e.dataTransfer?.files ?? []))}
      >
        <header>
          <h2>Report a problem</h2>
          <button class="tool plain" onClick={close} aria-label="Close">{Icon.close}</button>
        </header>
        <div class="dialog-body">
          {done.value ? <Finished report={done.value} /> : (
            <>
              <select value={kind.value} aria-label="What kind of problem" onChange={(e) => (kind.value = (e.target as HTMLSelectElement).value)}>
                <option value="">What is it about?</option>
                {KINDS.map(([id, label]) => <option key={id} value={id}>{label}</option>)}
              </select>
              <textarea
                rows={5} value={text.value} placeholder={"What did you do, what happened, and what should have happened?\nAny language is fine."}
                onInput={(e) => (text.value = (e.target as HTMLTextAreaElement).value)}
              />
              <div class="shots">
                {shots.value.map((shot, i) => (
                  <figure key={i}>
                    <img src={shot.url} alt="" />
                    <button aria-label="Remove this picture" onClick={() => (shots.value = shots.value.filter((_, k) => k !== i))}>{Icon.close}</button>
                  </figure>
                ))}
                <button class="add" onClick={() => input.current?.click()}>
                  <b>Add pictures</b>
                  <small>Press Win+Shift+S (Linux: Print), mark the part of the screen, then Ctrl+V here. Or drag files in.</small>
                </button>
                <input ref={input} type="file" accept="image/*" multiple hidden onChange={(e) => { const el = e.target as HTMLInputElement; addFiles([...(el.files ?? [])]).then(() => (el.value = "")); }} />
              </div>
              <details>
                <summary>What else goes into the report</summary>
                <ul>
                  <li>The app's version, settings and its list of recent problems.</li>
                  <li>Your system: Windows or Linux version, graphics card, window size. Not your name, no folders of yours.</li>
                  <li>{live ? "What the game's own page reported in the last ten minutes. That includes player names from the kill feed." : "What the game's own page reported in the last ten minutes, if it was running."}</li>
                </ul>
              </details>
              <p class="hint">Best right after it happened: the last ten minutes of the battle come along, so exactly the same situation can be looked at again.</p>
              {problem.value && <p class="hint strong">{problem.value}</p>}
            </>
          )}
        </div>
        <footer>
          {done.value ? <button onClick={close}>Done</button> : (
            <>
              <button onClick={close} disabled={busy.value}>Cancel</button>
              <button class="primary" onClick={save} disabled={busy.value || (!text.value.trim() && !kind.value)}>{busy.value ? "Collecting…" : "Make the report"}</button>
            </>
          )}
        </footer>
      </div>
    </div>
  );
}
