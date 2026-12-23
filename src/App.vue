<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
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
const template = ref("{YYYY}{MM}{DD}_{hh}{mm}{ss}");
const files = ref<ScannedFile[]>([]);
const checked = ref<Set<string>>(new Set());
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
const selected = ref<ScannedFile | null>(null);
const detailRows = ref<[string, string][]>([]);
const detailLoading = ref(false);

async function selectFile(f: ScannedFile) {
  selected.value = f;
  previewFailed.value = false;
  detailRows.value = [];
  detailLoading.value = true;
  try {
    detailRows.value = await invoke<[string, string][]>("read_detail", {
      path: f.path,
    });
  } finally {
    detailLoading.value = false;
  }
}
const leftWidth = ref(240);
const rightWidth = ref(320);
const colWidths = ref<Record<string, number>>({
  check: 36, name: 220, newName: 190, takenAt: 150,
  timezone: 70, source: 80, status: 80, size: 90,
});

function startPanelDrag(side: "left" | "right", event: MouseEvent) {
  const startX = event.clientX;
  const startWidth = side === "left" ? leftWidth.value : rightWidth.value;
  const onMove = (e: MouseEvent) => {
    const delta = e.clientX - startX;
    if (side === "left") {
      leftWidth.value = Math.min(480, Math.max(140, startWidth + delta));
    } else {
      rightWidth.value = Math.min(560, Math.max(180, startWidth - delta));
    }
  };
  const onUp = () => {
    window.removeEventListener("mousemove", onMove);
    window.removeEventListener("mouseup", onUp);
  };
  window.addEventListener("mousemove", onMove);
  window.addEventListener("mouseup", onUp);
  event.preventDefault();
}

function startColDrag(key: string, event: MouseEvent) {
  const startX = event.clientX;
  const startWidth = colWidths.value[key];
  const onMove = (e: MouseEvent) => {
    colWidths.value[key] = Math.max(40, startWidth + e.clientX - startX);
  };
  const onUp = () => {
    window.removeEventListener("mousemove", onMove);
    window.removeEventListener("mouseup", onUp);
  };
  window.addEventListener("mousemove", onMove);
  window.addEventListener("mouseup", onUp);
  event.preventDefault();
  event.stopPropagation();
}

interface DirNode {
  name: string;
  path: string;
  hasChildren: boolean;
  kind: string;
  depth: number;
  expanded: boolean;
  loaded: boolean;
}

const ICONS: Record<string, string> = {
  folder:
    '<svg viewBox="0 0 24 24" fill="#f7c948"><path d="M3 5a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>',
  drive:
    '<svg viewBox="0 0 24 24" fill="none" stroke="#8a94a6" stroke-width="1.8"><rect x="3" y="6" width="18" height="12" rx="2"/><circle cx="17.5" cy="14.5" r="1" fill="#8a94a6"/></svg>',
  desktop:
    '<svg viewBox="0 0 24 24" fill="none" stroke="#4a9eff" stroke-width="1.8"><rect x="3" y="4" width="18" height="12" rx="2"/><path d="M9 20h6M12 16v4"/></svg>',
  documents:
    '<svg viewBox="0 0 24 24" fill="none" stroke="#4a9eff" stroke-width="1.8"><path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4"/></svg>',
  pictures:
    '<svg viewBox="0 0 24 24" fill="none" stroke="#2fbf71" stroke-width="1.8"><rect x="3" y="5" width="18" height="14" rx="2"/><circle cx="9" cy="10" r="1.6"/><path d="M3 17l5-4 4 3 4-4 5 5"/></svg>',
  icloud:
    '<svg viewBox="0 0 24 24" fill="none" stroke="#4a9eff" stroke-width="1.8"><path d="M7 18a4 4 0 1 1 .6-7.96A5.5 5.5 0 0 1 18.3 12 3.5 3.5 0 0 1 17.5 18z"/></svg>',
  network:
    '<svg viewBox="0 0 24 24" fill="none" stroke="#4a9eff" stroke-width="1.8"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c3 3.5 3 14.5 0 18M12 3c-3 3.5-3 14.5 0 18"/></svg>',
  computer:
    '<svg viewBox="0 0 24 24" fill="none" stroke="#4a9eff" stroke-width="1.8"><rect x="3" y="4" width="18" height="12" rx="2"/><path d="M9 20h6M12 16v4"/></svg>',
  linux:
    '<svg viewBox="0 0 24 24" fill="none" stroke="#e8a13c" stroke-width="1.8"><path d="M12 3c3 0 5 3 5 7 0 5-2 11-5 11S7 15 7 10c0-4 2-7 5-7z"/><circle cx="10" cy="9" r="0.8" fill="#e8a13c"/><circle cx="14" cy="9" r="0.8" fill="#e8a13c"/></svg>',
  thispc:
    '<svg viewBox="0 0 24 24" fill="none" stroke="#4a9eff" stroke-width="1.8"><rect x="3" y="4" width="18" height="12" rx="2"/><path d="M9 20h6M12 16v4"/></svg>',
  home:
    '<svg viewBox="0 0 24 24" fill="none" stroke="#e08a3c" stroke-width="1.8"><path d="M4 11l8-7 8 7M6 9v11h12V9"/></svg>',
  videos:
    '<svg viewBox="0 0 24 24" fill="none" stroke="#9b59d0" stroke-width="1.8"><rect x="3" y="5" width="18" height="14" rx="2"/><path d="M10 9l5 3-5 3z" fill="#9b59d0"/></svg>',
  music:
    '<svg viewBox="0 0 24 24" fill="none" stroke="#e05a7a" stroke-width="1.8"><path d="M9 18V6l10-2v11"/><circle cx="6.5" cy="18" r="2.5"/><circle cx="16.5" cy="15" r="2.5"/></svg>',
  downloads:
    '<svg viewBox="0 0 24 24" fill="none" stroke="#4a9eff" stroke-width="1.8"><path d="M12 3v11M7 10l5 5 5-5M4 20h16"/></svg>',
};

const treeRoot = ref("");
const treeNodes = ref<DirNode[]>([]);

async function loadChildren(node: DirNode): Promise<DirNode[]> {
  const dirs = await invoke<{ name: string; path: string; hasChildren: boolean; kind: string }[]>(
    "list_dirs",
    { path: node.path },
  );
  return dirs.map((d) => ({
    ...d,
    depth: node.depth + 1,
    expanded: false,
    loaded: false,
  }));
}

async function initTree() {
  const roots = await invoke<{ name: string; path: string; hasChildren: boolean; kind: string }[]>(
    "list_roots",
  );
  const nodes: DirNode[] = [];
  let headerShown = "";
  for (const r of roots) {
    const section = ["thispc", "network", "linux", "drive", "icloud"].includes(
      r.kind,
    )
      ? "separator"
      : "快速访问";
    if (section && section !== headerShown) {
      nodes.push({
        name: section,
        path: `header:${section}`,
        hasChildren: false,
        kind: "header",
        depth: 0,
        expanded: false,
        loaded: true,
      });
      headerShown = section;
    }
    nodes.push({ ...r, depth: 0, expanded: false, loaded: false });
  }
  treeNodes.value = nodes;
}

onMounted(initTree);

/** Expand the tree down to a folder so it is visible and highlighted. */
async function expandTo(target: string) {
  const norm = (p: string) => p.replace(/\\/g, "/").replace(/\/$/, "").toLowerCase();
  const targetNorm = norm(target);
  for (let guard = 0; guard < 64; guard++) {
    const node = treeNodes.value.find(
      (n) =>
        !n.expanded &&
        n.hasChildren &&
        (targetNorm === norm(n.path) ||
          targetNorm.startsWith(norm(n.path) + "/") ||
          // drive root "c:" vs target "c:/..."
          targetNorm.startsWith(norm(n.path))),
    );
    if (!node) break;
    await toggleNode(node);
    if (norm(node.path) === targetNorm) break;
  }
}

async function toggleNode(node: DirNode) {
  const index = treeNodes.value.indexOf(node);
  if (node.expanded) {
    // collapse: drop all deeper nodes until same-or-shallower depth
    let end = index + 1;
    while (end < treeNodes.value.length && treeNodes.value[end].depth > node.depth) {
      end++;
    }
    treeNodes.value.splice(index + 1, end - index - 1);
    node.expanded = false;
  } else {
    const children = await loadChildren(node);
    treeNodes.value.splice(index + 1, 0, ...children);
    node.expanded = true;
    node.loaded = true;
  }
}

async function openNode(node: DirNode) {
  if (["thispc", "network", "linux"].includes(node.kind)) {
    await toggleNode(node);
    return;
  }
  folder.value = node.path;
  await scan(false);
}

const previewSrc = computed(() =>
  selected.value ? convertFileSrc(selected.value.path) : "",
);
const previewFailed = ref(false);

const breadcrumbs = computed(() => {
  const raw = folder.value.trim();
  if (!raw) return [];
  const isUnc = raw.startsWith("\\\\");
  const parts = raw.split(/[\\/]+/).filter(Boolean);
  const crumbs: { name: string; path: string }[] = [];
  if (isUnc) {
    // \\NAS\share\dir
    let acc = "\\\\" + (parts[0] ?? "");
    crumbs.push({ name: parts[0] ?? "", path: acc });
    for (const part of parts.slice(1)) {
      acc += "\\" + part;
      crumbs.push({ name: part, path: acc });
    }
  } else if (/^[A-Za-z]:$/.test(parts[0] ?? "")) {
    let acc = parts[0] + "\\";
    crumbs.push({ name: `本地磁盘 (${parts[0]})`, path: acc });
    for (const part of parts.slice(1)) {
      acc = acc.endsWith("\\") ? acc + part : acc + "\\" + part;
      crumbs.push({ name: part, path: acc });
    }
  } else {
    let acc = raw.startsWith("/") ? "" : "";
    for (const part of parts) {
      acc += "/" + part;
      crumbs.push({ name: part, path: acc });
    }
  }
  return crumbs;
});

async function openCrumb(path: string) {
  folder.value = path;
  await expandTo(path);
  await scan(false);
}

async function goToFolder() {
  // Windows "复制为路径" wraps the path in double quotes; strip them
  // so a pasted path works as-is.
  const target = folder.value.trim().replace(/^"+|"+$/g, "").trim();
  if (!target) return;
  folder.value = target;
  await expandTo(target);
  await scan(false);
}

async function pickFolder() {
  const selected = await open({ directory: true, multiple: false });
  if (typeof selected === "string") {
    folder.value = selected;
    await expandTo(selected);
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
        forceRescan: force,
      },
    );
    files.value = result.files;
    checked.value = new Set(result.files.map((f) => f.path));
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
  const originalExt = f.name.includes(".") ? f.name.split(".").pop() : f.extension;
  return `${out}.${originalExt}`;
}

function fileStatus(f: ScannedFile): string {
  if (!f.takenAt) return t("fileStatus.noTime");
  return previewName(f) === f.name ? t("fileStatus.conforming") : t("fileStatus.ready");
}

function toggleChecked(f: ScannedFile) {
  if (checked.value.has(f.path)) checked.value.delete(f.path);
  else checked.value.add(f.path);
  checked.value = new Set(checked.value);
}

const openMenu = ref<string | null>(null);
function menuAction(action: () => void) {
  openMenu.value = null;
  action();
}
function selectAll() {
  checked.value = new Set(files.value.map((f) => f.path));
}
function selectNone() {
  checked.value = new Set();
}
function invertSelection() {
  checked.value = new Set(
    files.value.filter((f) => !checked.value.has(f.path)).map((f) => f.path),
  );
}
async function exitApp() {
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  await getCurrentWindow().close();
}
function showAbout() {
  alert("ShutterTidy 0.1.0\n照片整理工具");
}

function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}
</script>

<template>
  <div class="layout">
    <nav class="menubar" @mouseleave="openMenu = null">
      <div class="menu" @mouseenter="openMenu && (openMenu = 'file')">
        <button :class="{ open: openMenu === 'file' }" @click="openMenu = openMenu === 'file' ? null : 'file'">{{ t("menu.file") }}</button>
        <div v-if="openMenu === 'file'" class="dropdown">
          <button @click="menuAction(pickFolder)">{{ t("menu.openFolder") }}</button>
          <button :disabled="!folder" @click="menuAction(() => scan(false))">{{ t("menu.rescan") }}</button>
          <button :disabled="!folder" @click="menuAction(() => scan(true))">{{ t("menu.forceRescan") }}</button>
          <div class="separator"></div>
          <button @click="menuAction(exitApp)">{{ t("menu.exit") }}</button>
        </div>
      </div>
      <div class="menu" @mouseenter="openMenu && (openMenu = 'edit')">
        <button :class="{ open: openMenu === 'edit' }" @click="openMenu = openMenu === 'edit' ? null : 'edit'">{{ t("menu.edit") }}</button>
        <div v-if="openMenu === 'edit'" class="dropdown">
          <button @click="menuAction(selectAll)">{{ t("menu.selectAll") }}</button>
          <button @click="menuAction(selectNone)">{{ t("menu.selectNone") }}</button>
          <button @click="menuAction(invertSelection)">{{ t("menu.invertSelection") }}</button>
        </div>
      </div>
      <div class="menu" @mouseenter="openMenu && (openMenu = 'view')">
        <button :class="{ open: openMenu === 'view' }" @click="openMenu = openMenu === 'view' ? null : 'view'">{{ t("menu.view") }}</button>
        <div v-if="openMenu === 'view'" class="dropdown">
          <button @click="menuAction(() => (activePanel = 'details'))">{{ t("menu.details") }}</button>
          <button @click="menuAction(() => (activePanel = 'map'))">{{ t("menu.map") }}</button>
        </div>
      </div>
      <div class="menu" @mouseenter="openMenu && (openMenu = 'tools')">
        <button :class="{ open: openMenu === 'tools' }" @click="openMenu = openMenu === 'tools' ? null : 'tools'">{{ t("menu.tools") }}</button>
        <div v-if="openMenu === 'tools'" class="dropdown">
          <button disabled>{{ t("menu.execute") }}</button>
          <button disabled>{{ t("menu.undo") }}</button>
        </div>
      </div>
      <div class="menu" @mouseenter="openMenu && (openMenu = 'help')">
        <button :class="{ open: openMenu === 'help' }" @click="openMenu = openMenu === 'help' ? null : 'help'">{{ t("menu.help") }}</button>
        <div v-if="openMenu === 'help'" class="dropdown">
          <button @click="menuAction(showAbout)">{{ t("menu.about") }}</button>
        </div>
      </div>
    </nav>

    <header class="toolbar">
      <button @click="pickFolder">{{ t("toolbar.openFolder") }}</button>
      <button :disabled="!folder || scanning" @click="scan(false)">
        {{ t("toolbar.rescan") }}
      </button>
      <button :disabled="!folder || scanning" @click="scan(true)">
        {{ t("toolbar.forceRescan") }}
      </button>
      <span class="toolbar-sep"></span>
      <button disabled>{{ t("menu.execute") }}</button>
      <button disabled>{{ t("menu.undo") }}</button>
      <span class="toolbar-sep"></span>
      <label class="template">
        {{ t("toolbar.template") }}
        <input v-model="template" type="text" spellcheck="false" />
      </label>
      <input class="folder-input" v-model="folder" :placeholder="t('toolbar.pathPlaceholder')" @keyup.enter="goToFolder" />
    </header>

    <main class="main">
      <aside class="left" :style="{ width: `${leftWidth}px` }">
        <div class="tree">
          <div
            v-for="node in treeNodes"
            :key="node.path"
            class="tree-node"
            :class="{
              active: folder === node.path,
              'tree-header': node.kind === 'header',
              'tree-separator': node.name === 'separator',
            }"
            :style="{ paddingLeft: `${8 + node.depth * 16}px` }"
            :title="node.path"
            @click="node.kind !== 'header' && openNode(node)"
          >
            <span
              class="tree-arrow"
              @click.stop="node.hasChildren && toggleNode(node)"
            >{{ node.hasChildren ? (node.expanded ? "▾" : "▸") : "" }}</span>
            <span class="tree-icon" v-html="ICONS[node.kind] ?? ICONS.folder"></span>
            <span v-if="node.name !== 'separator'" class="tree-name">{{ node.name }}</span>
          </div>
        </div>
        <div class="preview">
          <img
            v-if="selected && !previewFailed"
            :key="selected.path"
            :src="previewSrc"
            @error="previewFailed = true"
          />
          <p v-else class="hint">{{ selected ? selected.name : t("panel.selectHint") }}</p>
        </div>
      </aside>

      <div class="splitter" @mousedown="startPanelDrag('left', $event)"></div>

      <section class="center">
        <nav class="breadcrumb">
          <template v-for="(crumb, i) in breadcrumbs" :key="crumb.path">
            <span v-if="i > 0" class="crumb-sep">▸</span>
            <button class="crumb" @click="openCrumb(crumb.path)">{{ crumb.name }}</button>
          </template>
        </nav>
        <table>
          <colgroup>
            <col v-for="(w, key) in colWidths" :key="key" :style="{ width: `${w}px` }" />
          </colgroup>
          <thead>
            <tr>
              <th><input type="checkbox" /><span class="col-handle" @mousedown="startColDrag('check', $event)"></span></th>
              <th>{{ t("table.originalName") }}<span class="col-handle" @mousedown="startColDrag('name', $event)"></span></th>
              <th>{{ t("table.newName") }}<span class="col-handle" @mousedown="startColDrag('newName', $event)"></span></th>
              <th>{{ t("table.takenAt") }}<span class="col-handle" @mousedown="startColDrag('takenAt', $event)"></span></th>
              <th>{{ t("table.timezone") }}<span class="col-handle" @mousedown="startColDrag('timezone', $event)"></span></th>
              <th>{{ t("table.source") }}<span class="col-handle" @mousedown="startColDrag('source', $event)"></span></th>
              <th>{{ t("table.status") }}<span class="col-handle" @mousedown="startColDrag('status', $event)"></span></th>
              <th>{{ t("table.size") }}<span class="col-handle" @mousedown="startColDrag('size', $event)"></span></th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="f in files" :key="f.path" :class="{ selected: selected?.path === f.path }" @click="selectFile(f)">
              <td><input type="checkbox" :checked="checked.has(f.path)" @change="toggleChecked(f)" @click.stop /></td>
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

      <div class="splitter" @mousedown="startPanelDrag('right', $event)"></div>

      <aside class="right" :style="{ width: `${rightWidth}px` }">
        <div class="tabs">
          <button :class="{ active: activePanel === 'details' }" @click="activePanel = 'details'">
            {{ t("panel.details") }}
          </button>
          <button :class="{ active: activePanel === 'map' }" @click="activePanel = 'map'">
            {{ t("panel.map") }}
          </button>
        </div>
        <div v-if="activePanel === 'details'" class="panel">
          <p v-if="!selected" class="hint">{{ t("panel.selectHint") }}</p>
          <p v-else-if="detailLoading" class="hint">{{ t("status.scanning") }}</p>
          <table v-else class="detail-table">
            <tbody>
              <tr v-for="[k, v] in detailRows" :key="k">
                <td class="detail-key">{{ k }}</td>
                <td>{{ v }}</td>
              </tr>
            </tbody>
          </table>
        </div>
        <div v-else class="panel map">
          <iframe
            v-if="selected?.gpsLat != null && selected?.gpsLon != null"
            :src="`https://www.openstreetmap.org/export/embed.html?bbox=${selected.gpsLon - 0.01}%2C${selected.gpsLat - 0.01}%2C${selected.gpsLon + 0.01}%2C${selected.gpsLat + 0.01}&layer=mapnik&marker=${selected.gpsLat}%2C${selected.gpsLon}`"
          ></iframe>
          <p v-else class="hint">{{ t("panel.noGps") }}</p>
        </div>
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
.menubar {
  display: flex; gap: 2px; padding: 4px 8px;
  background: var(--panel); border: 1px solid var(--border); border-radius: var(--radius);
}
.menu { position: relative; }
.menu > button { border: none; background: transparent; padding: 5px 12px; border-radius: 6px; }
.menu > button:hover, .menu > button.open { background: var(--accent-soft); color: var(--accent); }
.dropdown {
  position: absolute; top: calc(100% + 4px); left: 0; z-index: 50; min-width: 180px;
  background: var(--panel); border: 1px solid var(--border); border-radius: 10px;
  padding: 6px; box-shadow: 0 8px 24px rgba(0, 0, 0, 0.18);
  display: flex; flex-direction: column;
}
.dropdown button { border: none; background: transparent; text-align: left; padding: 7px 10px; border-radius: 6px; }
.dropdown button:hover:not(:disabled) { background: var(--accent-soft); color: var(--accent); }
.dropdown .separator { height: 1px; background: var(--border); margin: 5px 4px; }
.toolbar {
  display: flex; align-items: center; gap: 14px; padding: 10px 14px;
  background: var(--panel); border: 1px solid var(--border); border-radius: var(--radius);
}
.toolbar-sep { width: 1px; height: 22px; background: var(--border); margin: 0 4px; }
.breadcrumb {
  display: flex; align-items: center; gap: 2px; flex-wrap: wrap;
  padding: 6px 10px; background: var(--panel);
  border: 1px solid var(--border); border-radius: var(--radius);
  margin-bottom: 10px; min-height: 36px;
}
.crumb { border: none; background: transparent; padding: 4px 8px; border-radius: 6px; }
.crumb:hover { background: var(--accent-soft); color: var(--accent); }
.crumb-sep { color: var(--muted); font-size: 11px; }
.toolbar .folder-input { flex: 1; min-width: 120px; font-family: Consolas, monospace; font-size: 12px; }
.template { display: flex; align-items: center; gap: 8px; color: var(--muted); }
.template input { width: 260px; font-family: Consolas, "Cascadia Mono", monospace; }
.main { flex: 1; display: flex; gap: 10px; min-height: 0; }
.left {
  flex: none; background: var(--panel); border: 1px solid var(--border);
  border-radius: var(--radius); display: flex; flex-direction: column; overflow: hidden;
}
.left .tree { flex: 1; padding: 6px 0; overflow: auto; }
.tree-node {
  display: flex; align-items: center; gap: 4px; padding: 4px 8px;
  cursor: pointer; white-space: nowrap; border-radius: 6px; margin: 0 4px;
}
.tree-node:hover { background: var(--accent-soft); }
.tree-node.active { background: var(--accent-soft); color: var(--accent); }
.tree-arrow { flex: none; width: 14px; text-align: center; color: var(--muted); font-size: 11px; }
.tree-name { overflow: hidden; text-overflow: ellipsis; }
.tree-icon { flex: none; width: 18px; height: 18px; display: inline-flex; }
.tree-icon svg { width: 18px; height: 18px; }
.tree-header {
  color: var(--muted); font-size: 12px; font-weight: 600;
  cursor: default; padding-top: 10px;
}
.tree-header:hover { background: transparent; }
.tree-header .tree-arrow, .tree-header .tree-icon { display: none; }
.tree-separator {
  height: 1px; background: var(--border); margin: 8px 10px; padding: 0;
  cursor: default;
}
.tree-separator:hover { background: var(--border); }
.tree-separator .tree-arrow, .tree-separator .tree-icon { display: none; }
.left .preview {
  height: 220px; flex: none; border-top: 1px solid var(--border);
  background: var(--panel-2); display: flex; align-items: center; justify-content: center;
  overflow: hidden;
}
.left .preview img { max-width: 100%; max-height: 100%; object-fit: contain; }
.center {
  flex: 1; overflow: auto; background: var(--panel);
  border: 1px solid var(--border); border-radius: var(--radius);
}
table { border-collapse: collapse; table-layout: fixed; }
.splitter { flex: none; width: 6px; margin: 0 -8px; cursor: col-resize; z-index: 2; }
.splitter:hover { background: var(--accent-soft); }
th { position: relative; overflow: hidden; text-overflow: ellipsis; }
td { overflow: hidden; text-overflow: ellipsis; }
.col-handle {
  position: absolute; right: 0; top: 0; width: 6px; height: 100%;
  cursor: col-resize;
}
.col-handle:hover { background: var(--accent); }
th, td { padding: 7px 10px; border-bottom: 1px solid var(--border); text-align: left; white-space: nowrap; }
thead th {
  position: sticky; top: 0; background: var(--panel-2); color: var(--muted);
  font-weight: 600; font-size: 12px; letter-spacing: 0.04em;
}
tbody tr:hover { background: var(--accent-soft); }
tbody tr.selected { background: var(--accent-soft); }
.hint { color: var(--muted); padding: 16px; margin: 0; }
.detail-table { width: 100%; }
.detail-table td { white-space: normal; word-break: break-all; vertical-align: top; }
.detail-key { color: var(--muted); width: 42%; font-family: Consolas, monospace; font-size: 12px; }
.map iframe { width: 100%; height: 100%; border: none; }
.new-name { color: var(--accent); font-family: Consolas, "Cascadia Mono", monospace; }
.right {
  flex: none; background: var(--panel); border: 1px solid var(--border);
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
