<script setup lang="ts">
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

const { t } = useI18n();

interface ScannedFile {
  path: string;
  name: string;
  size: number;
  extension: string;
}

const folder = ref<string>("");
const includeSubfolders = ref(true);
const template = ref("{YYYY}{MM}{DD}_{hh}{mm}{ss}");
const files = ref<ScannedFile[]>([]);
const scanning = ref(false);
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
  try {
    files.value = await invoke<ScannedFile[]>("scan_folder", {
      path: folder.value,
      includeSubfolders: includeSubfolders.value,
      forceRescan: force,
    });
  } finally {
    scanning.value = false;
  }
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
              <td></td>
              <td></td>
              <td></td>
              <td></td>
              <td></td>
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
      <span>{{ scanning ? t("status.scanning") : t("status.ready") }}</span>
      <span>{{ t("status.total", { count: files.length }) }}</span>
      <span class="spacer"></span>
      <button disabled>{{ t("toolbar.undo") }}</button>
      <button disabled>{{ t("toolbar.execute") }}</button>
    </footer>
  </div>
</template>

<style scoped>
.layout { display: flex; flex-direction: column; height: 100vh; }
.toolbar {
  display: flex; align-items: center; gap: 12px; padding: 8px 12px;
  background: var(--panel); border-bottom: 1px solid var(--border);
}
.toolbar .folder { color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.template input { width: 260px; }
.main { flex: 1; display: flex; min-height: 0; }
.left { width: 240px; border-right: 1px solid var(--border); display: flex; flex-direction: column; }
.left .tree { flex: 1; padding: 8px; overflow: auto; }
.left .preview { height: 200px; border-top: 1px solid var(--border); }
.center { flex: 1; overflow: auto; background: var(--panel); }
table { border-collapse: collapse; width: 100%; }
th, td { padding: 4px 8px; border-bottom: 1px solid var(--border); text-align: left; white-space: nowrap; }
thead th { position: sticky; top: 0; background: var(--panel); }
.right { width: 320px; border-left: 1px solid var(--border); display: flex; flex-direction: column; }
.tabs { display: flex; }
.tabs button { flex: 1; padding: 6px; background: none; border: none; border-bottom: 2px solid transparent; color: var(--muted); cursor: pointer; }
.tabs button.active { color: var(--text); border-bottom-color: var(--accent); }
.panel { flex: 1; overflow: auto; }
.statusbar {
  display: flex; align-items: center; gap: 16px; padding: 6px 12px;
  background: var(--panel); border-top: 1px solid var(--border); color: var(--muted);
}
.spacer { flex: 1; }
</style>
