<script setup lang="ts">
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { onMounted } from "vue";
import { open } from "@tauri-apps/plugin-dialog";

const { t } = useI18n();

interface ScannedFile {
  path: string;
  name: string;
  size: number;
  extension: string;
  takenAt: string | null;
  timezone: string | null;
  timeSource: "exif" | "filename" | "modified";
  make: string | null;
  model: string | null;
  width: number | null;
  height: number | null;
  gpsLat: number | null;
  gpsLon: number | null;
}

const folder = ref<string>("");
const includeSubfolders = ref(true);
const template = ref("{YYYY}{MM}{DD}_{hh}{mm}{ss}");
const files = ref<ScannedFile[]>([]);
const scanning = ref(false);
const exiftoolFound = ref(true);
const metaMatched = ref(0);
const exifError = ref<string | null>(null);
const progress = ref<{ done: number; total: number } | null>(null);

onMounted(async () => {
  await listen<{ phase: string; done: number; total: number }>(
    "scan-progress",
    (event) => {
      progress.value = { done: event.payload.done, total: event.payload.total };
    },
  );
});
const activePanel = ref<"details" | "map">("details");

async function pickFolder() {
  const selected = await open({ directory: true, multiple: false });
  if (typeof selected === "string") {
    folder.value = selected;
    await scan(false);
  }
}

async function scan(force: boolean) {
  if (!folder.value) return;
  scanning.value = true;
  progress.value = null;
  try {
    const result = await invoke<{ files: ScannedFile[]; exiftoolFound: boolean; metaMatched: number; exifError: string | null }>(
      "scan_folder",
      {
        path: folder.value,
        includeSubfolders: includeSubfolders.value,
        forceRescan: force,
      },
    );
    files.value = result.files;
    exiftoolFound.value = result.exiftoolFound;
    metaMatched.value = result.metaMatched;
    exifError.value = result.exifError;
  } finally {
    scanning.value = false;
    progress.value = null;
  }
}

function previewName(f: ScannedFile): string {
  if (!f.takenAt) return "";
  const [date, time] = f.takenAt.split(" ");
  const [YYYY, MM, DD] = date.split("-");
  const [hh, mm, ss] = time.split(":");
  const vars: Record<string, string> = {
    YYYY, MM, DD, hh, mm, ss,
    date: `${YYYY}${MM}${DD}`,
    time: `${hh}${mm}${ss}`,
    make: f.make ?? "",
    model: f.model ?? "",
    name: f.name.replace(/\.[^.]+$/, ""),
    width: f.width?.toString() ?? "",
    height: f.height?.toString() ?? "",
    type: ["mp4", "mov", "m4v", "mkv", "avi", "3gp", "mts"].includes(f.extension) ? "VID" : "IMG",
  };
  let out = template.value.replace(/\{(\w+)\}/g, (_, key) => vars[key] ?? "");
  out = out.replace(/([_-])\1+/g, "$1").replace(/^[_-]+|[_-]+$/g, "");
  return `${out}.${f.extension}`;
}

function fileStatus(f: ScannedFile): string {
  if (!f.takenAt) return t("fileStatus.noTime");
  return previewName(f) === f.name ? t("fileStatus.conforming") : t("fileStatus.ready");
}

function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}
</script>

<template>
  <div class="layout">
    <header class="toolbar">
      <button @click="pickFolder">{{ t("toolbar.openFolder") }}</button>
      <label>
        <input v-model="includeSubfolders" type="checkbox" />
        {{ t("toolbar.includeSubfolders") }}
      </label>
      <label class="template">
        {{ t("toolbar.template") }}
        <input v-model="template" type="text" spellcheck="false" />
      </label>
      <button :disabled="!folder || scanning" @click="scan(false)">
        {{ t("toolbar.rescan") }}
      </button>
      <button :disabled="!folder || scanning" @click="scan(true)">
        {{ t("toolbar.forceRescan") }}
      </button>
      <span class="folder" :title="folder">{{ folder }}</span>
    </header>

    <main class="main">
      <aside class="left">
        <div class="tree">{{ folder || "—" }}</div>
        <div class="preview"></div>
      </aside>

      <section class="center">
        <table>
          <thead>
            <tr>
              <th><input type="checkbox" /></th>
              <th>{{ t("table.originalName") }}</th>
              <th>{{ t("table.newName") }}</th>
              <th>{{ t("table.takenAt") }}</th>
              <th>{{ t("table.timezone") }}</th>
              <th>{{ t("table.source") }}</th>
              <th>{{ t("table.status") }}</th>
              <th>{{ t("table.size") }}</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="f in files" :key="f.path">
              <td><input type="checkbox" checked /></td>
              <td>{{ f.name }}</td>
              <td class="new-name">{{ previewName(f) }}</td>
              <td>{{ f.takenAt ?? "" }}</td>
              <td>{{ f.timezone ?? "" }}</td>
              <td>{{ t(`source.${f.timeSource}`) }}</td>
              <td>{{ fileStatus(f) }}</td>
              <td>{{ formatSize(f.size) }}</td>
            </tr>
          </tbody>
        </table>
      </section>

      <aside class="right">
        <div class="tabs">
          <button :class="{ active: activePanel === 'details' }" @click="activePanel = 'details'">
            {{ t("panel.details") }}
          </button>
          <button :class="{ active: activePanel === 'map' }" @click="activePanel = 'map'">
            {{ t("panel.map") }}
          </button>
        </div>
        <div v-if="activePanel === 'details'" class="panel"></div>
        <div v-else class="panel map"></div>
      </aside>
    </main>

    <footer class="statusbar">
      <span v-if="scanning && progress">
        {{ t("status.scanningProgress", progress) }}
      </span>
      <span v-else>{{ scanning ? t("status.scanning") : t("status.ready") }}</span>
      <div v-if="scanning" class="progress-track">
        <div
          class="progress-bar"
          :style="{ width: progress && progress.total ? `${(progress.done / progress.total) * 100}%` : '15%' }"
        ></div>
      </div>
      <span>{{ t("status.total", { count: files.length }) }}</span>
      <span v-if="!exiftoolFound" class="warn">{{ t("status.exiftoolMissing") }}</span>
      <span v-else-if="files.length">EXIF {{ metaMatched }}/{{ files.length }}</span>
      <span v-if="exifError" class="warn" :title="exifError">{{ exifError }}</span>
      <span class="spacer"></span>
      <button disabled>{{ t("toolbar.undo") }}</button>
      <button disabled>{{ t("toolbar.execute") }}</button>
    </footer>
  </div>
</template>

<style scoped>
.layout { display: flex; flex-direction: column; height: 100vh; padding: 10px; gap: 10px; }
.toolbar {
  display: flex; align-items: center; gap: 14px; padding: 10px 14px;
  background: var(--panel); border: 1px solid var(--border); border-radius: var(--radius);
}
.toolbar .folder { color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.template { display: flex; align-items: center; gap: 8px; color: var(--muted); }
.template input { width: 260px; font-family: Consolas, "Cascadia Mono", monospace; }
.main { flex: 1; display: flex; gap: 10px; min-height: 0; }
.left {
  width: 240px; background: var(--panel); border: 1px solid var(--border);
  border-radius: var(--radius); display: flex; flex-direction: column; overflow: hidden;
}
.left .tree { flex: 1; padding: 12px; overflow: auto; color: var(--muted); word-break: break-all; }
.left .preview { height: 200px; border-top: 1px solid var(--border); background: var(--panel-2); }
.center {
  flex: 1; overflow: auto; background: var(--panel);
  border: 1px solid var(--border); border-radius: var(--radius);
}
table { border-collapse: collapse; width: 100%; }
th, td { padding: 7px 10px; border-bottom: 1px solid var(--border); text-align: left; white-space: nowrap; }
thead th {
  position: sticky; top: 0; background: var(--panel-2); color: var(--muted);
  font-weight: 600; font-size: 12px; letter-spacing: 0.04em;
}
tbody tr:hover { background: var(--accent-soft); }
.new-name { color: var(--accent); font-family: Consolas, "Cascadia Mono", monospace; }
.right {
  width: 320px; background: var(--panel); border: 1px solid var(--border);
  border-radius: var(--radius); display: flex; flex-direction: column; overflow: hidden;
}
.tabs { display: flex; padding: 6px; gap: 6px; }
.tabs button { flex: 1; border: none; background: transparent; color: var(--muted); border-radius: 8px; padding: 6px; }
.tabs button:hover { color: var(--text); }
.tabs button.active { background: var(--accent-soft); color: var(--accent); }
.panel { flex: 1; overflow: auto; }
.statusbar {
  display: flex; align-items: center; gap: 16px; padding: 8px 14px;
  background: var(--panel); border: 1px solid var(--border); border-radius: var(--radius);
  color: var(--muted);
}
.spacer { flex: 1; }
.warn { color: #ff9f0a; }
.progress-track {
  width: 220px; height: 6px; border-radius: 3px;
  background: var(--panel-2); border: 1px solid var(--border); overflow: hidden;
}
.progress-bar { height: 100%; background: var(--accent); border-radius: 3px; transition: width 0.2s; }
</style>
