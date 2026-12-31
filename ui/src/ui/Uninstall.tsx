// Uninstalling from inside the app: first the full list of what will be
// deleted and from where, then one button that does it.

import { signal } from "@preact/signals";
import { onWindows, shell } from "../transport";
import { size } from "./format";

interface Item { what: string; path: string; bytes: number; files: number }

const items = signal<Item[] | null>(null);
const open = signal(false);
const busy = signal(false);
const problem = signal("");

export async function askUninstall() {
  items.value = null;
  problem.value = "";
  open.value = true;
  try {
    items.value = (await shell<Item[]>("uninstall_plan")) ?? [];
  } catch (error) {
    problem.value = String((error as Error).message ?? error);
  }
}

async function removeEverything() {
  busy.value = true;
  problem.value = "";
  try {
    await shell("uninstall_everything");
    // the app closes by itself within a moment
  } catch (error) {
    problem.value = String((error as Error).message ?? error);
    busy.value = false;
  }
}

/** Closes the dialog, unless the app is already being removed. Says whether it was open. */
export function cancelUninstall(): boolean {
  const was = open.value;
  if (!busy.value) open.value = false;
  return was;
}

export function UninstallDialog() {
  if (!open.value) return null;
  const close = () => void cancelUninstall();
  const list = items.value;
  const total = list?.reduce((sum, item) => sum + item.bytes, 0) ?? 0;
  return (
    <div class="scrim" onClick={(e) => e.target === e.currentTarget && close()}>
      <div class="dialog uninstall material" role="alertdialog" aria-label="Uninstall">
        <header>
          <h2>Uninstall Nuclear Thunder Live?</h2>
        </header>
        <div class="dialog-body">
          <p class="lead">Everything the app has on this computer will be deleted{total > 0 ? ` (${size(total)})` : ""}. This cannot be undone.</p>
          {!list && !problem.value && <p class="hint">Looking for its files…</p>}
          {list && (
            <ul class="removal">
              {list.map((item) => {
                const recordings = item.what === "Your battle recordings";
                return (
                  <li key={item.path} class={recordings ? "warn" : ""}>
                    <span>
                      <b>{item.what}{recordings ? ` (${item.files})` : ""}</b>
                      <small class="path">{item.path}</small>
                      {recordings && (
                        <small>
                          Want to keep them? <button class="mini" onClick={() => shell("open_folder", { which: "recordings" })}>Open the folder</button> and copy them first.
                        </small>
                      )}
                    </span>
                    {item.bytes > 0 && <em>{size(item.bytes)}</em>}
                  </li>
                );
              })}
            </ul>
          )}
          <p class="hint">{onWindows ? "Also cleared: the app's name in Windows' own list of programs you have used. Not touched: War Thunder, your replays, and Microsoft WebView2, which belongs to Windows." : "Not touched: War Thunder and your replays."}</p>
          {problem.value && <p class="hint strong">{problem.value}</p>}
        </div>
        <footer>
          <button onClick={close} disabled={busy.value}>Keep the app</button>
          <button class="danger" onClick={removeEverything} disabled={busy.value || !list}>{busy.value ? "Removing…" : "Delete everything"}</button>
        </footer>
      </div>
    </div>
  );
}
