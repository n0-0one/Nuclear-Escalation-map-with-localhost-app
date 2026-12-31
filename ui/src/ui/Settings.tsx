import { recentProblems } from "../health";
import { APP_VERSION, changelogOpen } from "./Changelog";
import { signal } from "@preact/signals";
import { command, isDesktop, isWeb, onWindows, shell } from "../transport";
import { APP_PAGE } from "../web/Connect";
import { applySettings, core, manifest, prefs, setPref, settings, snapshot, view } from "../store";
import { settingsOpen } from "./Bar";
import { Icon, Slider, Stepper } from "./shared";
import { openReport } from "./Report";
import { askUninstall } from "./Uninstall";
import { appUpdate, checkForUpdate, installUpdate, updateMessage, updating } from "./updates";

const message = signal("");
const diagText = signal<string | null>(null);
interface AppInfo { version: string; pack_source: string; portable?: boolean; program_folder?: string; data_folder?: string }
const appInfo = signal<AppInfo | null>(null);

const percent = (n: number) => `${Math.round(n * 100)}%`;

/** Sizes, and how soon single vehicles appear. */
function ViewSettings() {
  const p = prefs.value;
  const choices: [typeof p.vehicles, string][] = [["early", "Sooner"], ["normal", "Normal"], ["late", "Later"]];
  return (
    <>
      <h3>Size</h3>
      <div class="group">
        <div class="row-info">
          <span>
            <b>Whole app</b>
            <small>{isDesktop ? "Also Ctrl and + or −; Ctrl 0 for normal size" : "In a browser: Ctrl and + or −"}</small>
          </span>
          {isDesktop && <Stepper value={p.uiScale} min={0.7} max={2} step={0.1} show={percent} onChange={(n) => setPref({ uiScale: n })} />}
        </div>
        <Slider label="Symbols on the map" value={p.symbolScale} min={0.7} max={2} step={0.05} show={percent} onChange={(n) => setPref({ symbolScale: n })} />
        <div class="row-info">
          <span>
            <b>Single vehicles appear</b>
            <small>While zooming in. Double-click the map to go straight there.</small>
          </span>
          <div class="seg inline">
            {choices.map(([id, text]) => <button key={id} class={p.vehicles === id ? "on" : ""} onClick={() => setPref({ vehicles: id })}>{text}</button>)}
          </div>
        </div>
      </div>
    </>
  );
}

/** What the engine warns about. */
function StrikeSettings() {
  const s = settings.value, c = core.value;
  if (!s || !c) return null;
  const yields = [...new Set(c.nukes.map((n) => n.yield_kt))].map((kt) => `${kt} kt`).join(", ");
  return (
    <>
      <h3>Strike alerts</h3>
      <div class="group">
        <Slider label="Blast radius to plan with" value={s.strike_radius_m} min={300} max={5000} step={100} show={(n) => `${n} m`} onChange={(n) => applySettings({ strike_radius_m: n })} />
        <Slider label="Smallest group worth showing" value={s.strike_min_units} min={3} max={30} step={1} show={(n) => `${n} units`} onChange={(n) => applySettings({ strike_min_units: n })} />
        <Slider label="Warn before a convoy arrives" value={s.alert_lead_s} min={30} max={300} step={10} show={(n) => `${n} s`} onChange={(n) => applySettings({ alert_lead_s: n })} />
        <Toggle label="Sound" hint="A soft tone when a convoy reaches an enemy site" on={prefs.value.sound} onClick={() => setPref({ sound: !prefs.value.sound })} />
      </div>
      <p class="hint">The game files give each bomb's yield ({yields}) but not its blast radius, so set the radius you see in game.</p>
    </>
  );
}

function Toggle(props: { label: string; hint?: string; on: boolean; onClick: () => void }) {
  return (
    <button class="switch-row" onClick={props.onClick} aria-pressed={props.on}>
      <span>
        <b>{props.label}</b>
        {props.hint && <small>{props.hint}</small>}
      </span>
      <i class={`switch ${props.on ? "on" : ""}`} />
    </button>
  );
}

/** A plain-text summary of what the game reported, to paste into a bug report. */
function buildDiagnostics(problems: string[]): string {
  const s = snapshot.value, c = core.value, m = manifest.value;
  if (!s) return "No data yet.";
  const report = {
    app: appInfo.value?.version ?? "browser",
    data: { game_version: c?.game_version, built: m?.generated, source: appInfo.value?.pack_source },
    link: s.link,
    demo: !!s.demo,
    unknown_map: s.unknown_map,
    bounds: s.bounds,
    battle: s.battle,
    player: s.player && { vehicle: s.player.vehicle, br: s.player.br, alt_m: s.player.alt_m, grid: s.player.grid },
    counts: { contacts: s.contacts.length, units_with_state: s.units.length, convoys: s.convoys.length, alerts: s.alerts.length, cues: s.cues.length },
    game_reported: s.diag,
    settings: s.settings,
    recent_problems: problems,
  };
  return JSON.stringify(report, null, 1);
}

async function copyDiagnostics() {
  const known = isDesktop ? await shell<string[]>("recent_problems").catch(() => null) : null;
  const text = buildDiagnostics(known ?? recentProblems());
  diagText.value = text;
  try {
    await navigator.clipboard.writeText(text);
    message.value = "Copied. Paste it wherever you report the problem.";
  } catch {
    message.value = "Select the text below and copy it.";
  }
}

export function closeSettings() {
  settingsOpen.value = false;
  diagText.value = null;
  message.value = "";
}

export function SettingsDialog() {
  if (!settingsOpen.value) return null;
  const s = snapshot.value, c = core.value, m = manifest.value, v = view.value;
  if (!s || !c) return null;
  if (isDesktop && !appInfo.value) shell<AppInfo>("app_info").then((info) => (appInfo.value = info)).catch(() => {});
  const close = closeSettings;
  const startDemo = () => command("demo_start", { level: v.level, variant: v.variant, era: v.era, team: v.team, speed: 1 }).then(close);
  const checkUpdate = async () => {
    message.value = "Checking…";
    try {
      message.value = (await shell<string>("update_data")) ?? "Updates are handled by the desktop app.";
    } catch (e) {
      message.value = String((e as Error).message ?? e);
    }
  };
  const colours = settings.value?.colours ?? "auto";
  const colourChoices: [typeof colours, string][] = [["auto", "Automatic"], ["usual", "Blue"], ["swapped", "Red"]];
  return (
    <div class="scrim" onClick={(e) => e.target === e.currentTarget && close()}>
      <div class="dialog material" role="dialog" aria-label="Settings">
        <header>
          <h2>Settings</h2>
          <button class="tool plain" onClick={close} aria-label="Close">{Icon.close}</button>
        </header>
        <div class="dialog-body">
          <ViewSettings />
          <StrikeSettings />

          <h3>Game</h3>
          <div class="group">
            <div class="row-info">
              <span>
                <b>Colour of your side</b>
                <small>Automatic works with any colours you chose in the game.</small>
              </span>
              <div class="seg inline">
                {colourChoices.map(([id, text]) => <button key={id} class={colours === id ? "on" : ""} onClick={() => applySettings({ colours: id })}>{text}</button>)}
              </div>
            </div>
          </div>
          <div class="buttons">
            {isWeb ? null : s.recording ? (
              <button onClick={() => command("record", { on: false })}>Stop recording</button>
            ) : (
              <button onClick={() => command("record", { on: true }).catch((e) => (message.value = String(e.message)))} disabled={!!s.demo}>Record this battle</button>
            )}
            <button onClick={() => command("reset_battle")}>Start over on this battle</button>
          </div>
          {s.recording && <p class="hint path">{s.recording}</p>}
          <p class="hint">The app only reads the page War Thunder itself serves on this computer (127.0.0.1:8111). It never touches the game's memory or files and sends nothing about you to the internet.</p>

          <h3>Something wrong?</h3>
          <div class="group">
            <div class="row-info">
              <span>
                <b>Report a problem</b>
                <small>Makes one file with everything needed to find the cause. You can add screenshots.</small>
              </span>
              <button onClick={() => (close(), openReport())}>Report…</button>
            </div>
            <div class="row-info">
              <span>
                <b>Diagnostics as text</b>
                <small>What the game reported and what the app made of it</small>
              </span>
              <button onClick={copyDiagnostics}>Copy</button>
            </div>
          </div>
          {diagText.value && <textarea class="diag" readOnly value={diagText.value} onFocus={(e) => (e.target as HTMLTextAreaElement).select()} />}

          <h3>Demo battle</h3>
          <div class="buttons">
            {s.demo ? (
              <>
                <button onClick={() => command("demo_stop")}>Stop demo</button>
                {[1, 4, 10].map((speed) => (
                  <button key={speed} class={s.demo?.speed === speed ? "on" : ""} onClick={() => command("demo_speed", { speed })}>{speed}×</button>
                ))}
              </>
            ) : (
              <button onClick={startDemo}>Start a demo battle</button>
            )}
          </div>
          <p class="hint">A simulated battle on the map chosen at the top left, built from the real mission data.</p>

          {isDesktop && (
            <>
              <h3>Mini map window</h3>
              <div class="buttons">
                <button onClick={() => shell("overlay", { action: "show" })}>Show</button>
                <button onClick={() => shell("overlay", { action: "hide" })}>Hide</button>
                <button onClick={() => shell("overlay", { action: "locked" })}>Click-through</button>
                <button onClick={() => shell("overlay", { action: "unlocked" })}>Movable</button>
              </div>
              <p class="hint">A small always-on-top window with nearby threats and alerts. Run the game in borderless or windowed mode to see it over the game.</p>
            </>
          )}

          <h3>App</h3>
          <div class="group">
            <div class="row-info">
              <span>
                <b>Nuclear Thunder Live {appInfo.value?.version ?? APP_VERSION}</b>
                <small>
                  {appUpdate.value?.newer
                    ? `Version ${appUpdate.value.latest} is available.`
                    : appUpdate.value
                      ? "You have the latest version."
                      : isDesktop ? "Looks for a new version every minute." : isWeb ? "Browser version. The app adds your phone, a mini map over the game and works with the page closed." : "Running in a browser."}
                </small>
              </span>
              <span class="row-buttons">
                <button onClick={() => (close(), (changelogOpen.value = true))}>Changelog</button>
                {isWeb && <a class="button" href={APP_PAGE} target="_blank" rel="noopener">Get the app</a>}
                {isDesktop && !appUpdate.value?.newer && <button onClick={() => checkForUpdate(true)}>Check now</button>}
                {appUpdate.value?.newer && <button class="primary" disabled={!!updating.value} onClick={() => (close(), installUpdate())}>Update now</button>}
              </span>
            </div>
          </div>
          {updateMessage.value && <p class="hint strong">{updateMessage.value}</p>}
          {appUpdate.value?.newer && <p class="hint">The app downloads the new version, checks it and restarts with it by itself. Your settings are kept.</p>}

          {isDesktop && appInfo.value?.data_folder && (
            <>
              <h3>Folders</h3>
              <div class="group">
                <div class="row-info">
                  <span>
                    <b>Program</b>
                    <small class="path">{appInfo.value.program_folder}</small>
                  </span>
                  <button onClick={() => shell("open_folder", { which: "program" })}>Open</button>
                </div>
                <div class="row-info">
                  <span>
                    <b>Settings, map updates and recordings</b>
                    <small class="path">{appInfo.value.data_folder}</small>
                  </span>
                  <button onClick={() => shell("open_folder", { which: "data" })}>Open</button>
                </div>
              </div>
              <p class="hint">
                {appInfo.value.portable
                  ? "Portable copy: everything this app uses lives in its own folder. Move or delete the folder and that is all."
                  : onWindows && "Want everything in one folder? Use the portable version instead of the installer."}
              </p>
            </>
          )}

          {isDesktop && (
            <>
              <h3>Remove the app</h3>
              <div class="group">
                <div class="row-info">
                  <span>
                    <b>Uninstall</b>
                    <small>Shows everything that will be deleted before anything happens.</small>
                  </span>
                  <button class="danger" onClick={() => (close(), askUninstall())}>Uninstall…</button>
                </div>
              </div>
            </>
          )}

          <h3>Map data</h3>
          <dl class="facts">
            <dt>Game version</dt><dd>{c.game_version}</dd>
            <dt>Built</dt><dd>{m?.generated?.slice(0, 10) ?? "—"}</dd>
            {appInfo.value && (<><dt>App version</dt><dd>{appInfo.value.version}</dd></>)}
          </dl>
          {(m?.pending_game_changes?.length ?? 0) > 0 && <p class="hint">The game's event files changed after the weapon ranges in this data were extracted. Unit positions are current; ranges may lag until the next update.</p>}
          <div class="buttons">
            {isDesktop && <button onClick={checkUpdate}>Check for new map data</button>}
          </div>
          {message.value && <p class="hint strong">{message.value}</p>}
          <p class="hint">Unit positions, battle ratings and names come from the public War Thunder datamine. Weapon ranges, terrain and roads come from majorlier's Nuclear Thunder Interactive Map. Not affiliated with Gaijin Entertainment.</p>
        </div>
      </div>
    </div>
  );
}
