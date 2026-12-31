import { signal } from "@preact/signals";
import { useEffect } from "preact/hooks";
import { MapView } from "./map/MapView";
import { level, loadError, notice, noticeRestart, prefs, snapshot } from "./store";
import { isDesktop, isWeb, shell } from "./transport";
import { Bar, openPopover, settingsOpen, ThreatChip } from "./ui/Bar";
import { UpdateBanner } from "./ui/Update";
import { bannerShown, fighting, startUpdateChecks } from "./ui/updates";
import { FILTERS, pickFilter, selected, setPref } from "./store";
import { closeSettings, SettingsDialog } from "./ui/Settings";
import { announceUpdate, Changelog, changelogOpen } from "./ui/Changelog";
import { HoverCard, Sidebar } from "./ui/Sidebar";
import { Safe } from "./ui/Safe";
import { ShareDialog, shareOpen, watchShare } from "./ui/Share";
import { ReportDialog, reportOpen } from "./ui/Report";
import { ReviewBar } from "./ui/Review";
import { closeReview, review } from "./review";
import { guest, line } from "./remote";
import { Pair } from "./Pair";
import { Connect } from "./web/Connect";
import { cancelUninstall, UninstallDialog } from "./ui/Uninstall";

const cursor = signal<[number, number] | null>(null);

function gridRef(world: [number, number]): string {
  const l = level.value;
  if (!l?.grid_step) return "";
  const column = Math.floor((world[0] - l.bounds[0]) / l.grid_step[0]);
  const row = Math.floor((l.bounds[3] - world[1]) / l.grid_step[1]);
  if (row < 0 || row > 25 || column < 0) return "";
  return `${String.fromCharCode(65 + row)}${column + 1}`;
}

/** A short, quiet tone when a column reaches an enemy site. */
function useAlertTone() {
  useEffect(() => {
    const known = new Set<string>();
    let audio: AudioContext | null = null;
    return snapshot.subscribe((s) => {
      if (!s) return;
      const now = s.alerts.filter((a) => a.phase === "now" && a.kind === "stack").map((a) => a.id);
      const fresh = now.some((id) => !known.has(id));
      known.clear();
      now.forEach((id) => known.add(id));
      if (!fresh || !prefs.value.sound || review.peek()) return;
      try {
        audio ??= new AudioContext();
        const osc = audio.createOscillator(), gain = audio.createGain();
        osc.type = "sine";
        osc.frequency.setValueAtTime(660, audio.currentTime);
        osc.frequency.exponentialRampToValueAtTime(880, audio.currentTime + 0.18);
        gain.gain.setValueAtTime(0.0001, audio.currentTime);
        gain.gain.exponentialRampToValueAtTime(0.06, audio.currentTime + 0.04);
        gain.gain.exponentialRampToValueAtTime(0.0001, audio.currentTime + 0.5);
        osc.connect(gain).connect(audio.destination);
        osc.start();
        osc.stop(audio.currentTime + 0.55);
      } catch {
        /* no audio device: the glow on the map is enough */
      }
    });
  }, []);
}

/** Keys: F follow me, Esc close, 1-9 filters, 0 all, E enemy only, P side panel, Ctrl + and − size. */
function useShortcuts() {
  useEffect(() => {
    startUpdateChecks();
    announceUpdate();
    if (isDesktop) watchShare();
    else if (!isWeb) {
      // only the player's own computer may let others in
      const stop = line.subscribe((state) => state === "on" && !guest.peek() && (setTimeout(() => stop()), watchShare()));
    }
    const onKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement;
      if (isDesktop && event.ctrlKey && !event.altKey && /^[-+=0_]$/.test(event.key)) {
        // Ctrl and + or − resize the whole app, as in a browser
        const step = event.key === "0" ? 0 : event.key === "-" || event.key === "_" ? -0.1 : 0.1;
        setPref({ uiScale: step ? Math.min(2, Math.max(0.7, Math.round((prefs.value.uiScale + step) * 10) / 10)) : 1 });
        event.preventDefault();
        return;
      }
      if (event.key === "Escape" && (settingsOpen.value || changelogOpen.value || shareOpen.value || reportOpen.value || cancelUninstall())) {
        changelogOpen.value = shareOpen.value = reportOpen.value = false;
        closeSettings();
        return;
      }
      if (target.closest("input, textarea, select") || event.altKey || event.ctrlKey || event.metaKey) return;
      const key = event.key.toLowerCase();
      if (key === "escape") {
        if (openPopover.value) openPopover.value = null;
        else if (selected.value !== null) selected.value = null;
        else if (review.value) closeReview();
      } else if (key === "f") setPref({ follow: !prefs.value.follow });
      else if (key === "e") setPref({ enemyOnly: !prefs.value.enemyOnly });
      else if (key === "p") setPref({ rail: !prefs.value.rail });
      else if (key === "0") pickFilter(null, false);
      else if (/^[1-9]$/.test(key) && FILTERS[Number(key) - 1]) pickFilter(FILTERS[Number(key) - 1].id, event.shiftKey);
      else return;
      event.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
}

/** Grid square and distance under the pointer. */
function Readout() {
  const position = cursor.value;
  const player = snapshot.value?.player;
  const square = position && gridRef(position);
  return (
    <div class="readout material">
      {position && (square || player) ? (
        <>
          {square && <b>{square}</b>}
          {player && <span>{(Math.hypot(position[0] - player.p[0], position[1] - player.p[1]) / 1000).toFixed(1)} km from you</span>}
        </>
      ) : (
        <span>Drag to move · scroll or double-click to zoom · point at anything for details</span>
      )}
    </div>
  );
}

export function App() {
  useAlertTone();
  useShortcuts();
  if (line.value === "key") return <Pair />;
  return (
    <div class="app" onPointerDownCapture={(e) => !(e.target as HTMLElement).closest(".anchor") && openPopover.value && (openPopover.value = null)}>
      <Safe name="Map"><MapView onCursor={(world) => (cursor.value = world)} /></Safe>
      <Safe name="Bar"><Bar /></Safe>
      <Safe name="Messages"><ThreatChip /></Safe>
      <Safe name="Side panel"><Sidebar /></Safe>
      <Safe name="Card"><HoverCard /></Safe>
      <Safe name="Readout">{review.value ? <ReviewBar /> : <Readout />}</Safe>
      <div class="banners">
        {loadError.value && <div class="banner error material">{loadError.value}</div>}
        {line.value === "lost" && <div class="banner error material">The app does not answer. Is it still running{guest.value ? " on the PC, and is this device in the same Wi-Fi" : ""}? This page connects again by itself.</div>}
        {/* updating restarts the app too, and brings the newest map data along */}
        {!loadError.value && !bannerShown.value && !fighting.value && notice.value && (
          <div class="banner material">
            <span>{notice.value}</span>
            {noticeRestart.value && <button onClick={() => shell("restart_app")}>Restart now</button>}
            <button class="plain" onClick={() => ((notice.value = null), (noticeRestart.value = false))}>Later</button>
          </div>
        )}
        <UpdateBanner />
      </div>
      {isWeb && <Safe name="Connect"><Connect /></Safe>}
      <Safe name="Settings"><SettingsDialog /></Safe>
      <Safe name="Changelog"><Changelog /></Safe>
      <Safe name="Phone"><ShareDialog /></Safe>
      <Safe name="Report"><ReportDialog /></Safe>
      <Safe name="Uninstall"><UninstallDialog /></Safe>
    </div>
  );
}
