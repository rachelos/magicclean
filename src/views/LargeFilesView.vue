<script setup lang="ts">
import { FolderOpen, Search } from "@lucide/vue";
import { computed, onMounted, onUnmounted, ref } from "vue";
import { api, onProgress, type UnlistenFn } from "../api";
import ProgressBar from "../components/ProgressBar.vue";
import type { LargeFile, ProgressEvent } from "../types";
import { defaultRoot, getOS } from "../utils/platform";
import { formatBytes, formatTime } from "../utils/format";

const root = ref("C:\\");
const os = ref("windows");
const rootPlaceholder = computed(() =>
  os.value === "windows" ? "例如 C:\\ 或 D:\\Downloads" : "例如 / 或 /home/用户名/Downloads",
);
const minSizeMb = ref(100);
const limit = ref(200);
const files = ref<LargeFile[]>([]);
const scanning = ref(false);
const progress = ref<ProgressEvent | null>(null);
const error = ref("");
const scanned = ref(false);
const extFilter = ref("");
let unlisten: UnlistenFn | null = null;

onMounted(async () => {
  os.value = await getOS();
  root.value = defaultRoot(os.value);
  unlisten = await onProgress((e) => {
    if (e.phase === "large") progress.value = { ...e };
  });
});
onUnmounted(() => unlisten?.());

async function doScan() {
  if (!root.value.trim()) {
    error.value = "请输入要扫描的路径";
    return;
  }
  scanning.value = true;
  error.value = "";
  progress.value = { phase: "large", current: 0, total: 0, message: "准备扫描…" };
  try {
    files.value = await api.scanLargeFiles(root.value.trim(), minSizeMb.value, limit.value);
    scanned.value = true;
  } catch (e) {
    error.value = String(e);
  } finally {
    scanning.value = false;
    progress.value = null;
  }
}

const totalSize = () => files.value.reduce((s, f) => s + f.size, 0);

// 按扩展名过滤（大小写不敏感，可省略前导点）
const filtered = computed(() => {
  const kw = extFilter.value.trim().toLowerCase().replace(/^\./, "");
  if (!kw) return files.value;
  return files.value.filter((f) => (f.extension || "").toLowerCase() === kw);
});
const filteredSize = computed(() => filtered.value.reduce((s, f) => s + f.size, 0));

async function reveal(path: string) {
  try {
    await api.reveal(path);
  } catch {
    /* ignore */
  }
}
</script>

<template>
  <div class="view">
    <div class="page-header">
      <div class="page-title">大文件查找</div>
      <div class="page-desc">找出占用空间最多的文件，按需手动处理</div>
    </div>
    <div class="page-body">
      <div class="card">
        <div class="form-row">
          <div class="form-field" style="flex: 1">
            <label>扫描路径</label>
            <input v-model="root" class="input input-wide" :placeholder="rootPlaceholder" />
          </div>
          <div class="form-field">
            <label>大小 ≥</label>
            <input v-model.number="minSizeMb" class="input input-num" type="number" min="1" />
            <label>MB</label>
          </div>
          <div class="form-field">
            <label>最多显示</label>
            <input v-model.number="limit" class="input input-num" type="number" min="10" max="2000" />
            <label>个</label>
          </div>
          <div class="form-field">
            <label>类型过滤</label>
            <input v-model="extFilter" class="input" style="width: 110px" placeholder="如 exe / mp4" />
          </div>
          <button class="btn btn-primary" :disabled="scanning" @click="doScan">
            <Search v-if="!scanning" :size="14" />
            <span>{{ scanning ? "扫描中…" : "扫描" }}</span>
          </button>
        </div>
        <ProgressBar :event="progress" />
        <div v-if="error" class="notice notice-warn">{{ error }}</div>
      </div>

      <template v-if="scanned">
        <div class="stat-grid">
          <div class="stat-card">
            <div class="stat-label">找到大文件</div>
            <div class="stat-value">{{ files.length }} 个</div>
            <div class="stat-sub">合计 {{ formatBytes(totalSize()) }}</div>
          </div>
          <div v-if="extFilter.trim()" class="stat-card">
            <div class="stat-label">过滤匹配</div>
            <div class="stat-value">{{ filtered.length }} 个</div>
            <div class="stat-sub">合计 {{ formatBytes(filteredSize) }}</div>
          </div>
        </div>

        <div class="card" style="padding: 0; overflow: hidden">
          <table class="data-table">
            <thead>
              <tr>
                <th>#</th>
                <th>文件</th>
                <th style="width: 90px">大小</th>
                <th style="width: 90px">类型</th>
                <th style="width: 150px">修改时间</th>
                <th style="width: 60px"></th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="(f, i) in filtered" :key="f.path">
                <td class="text-faint">{{ i + 1 }}</td>
                <td class="path-cell mono" :title="f.path">{{ f.path }}</td>
                <td class="size-cell">{{ formatBytes(f.size) }}</td>
                <td><span class="badge badge-dim">{{ f.extension || "?" }}</span></td>
                <td class="text-dim" style="font-size: 12px">{{ formatTime(f.modified_ms) }}</td>
                <td>
                  <button class="btn btn-sm" @click="reveal(f.path)" title="打开所在位置">
                    <FolderOpen :size="14" />
                  </button>
                </td>
              </tr>
            </tbody>
          </table>
          <div v-if="filtered.length === 0" class="empty">
            {{ extFilter.trim() ? "没有符合过滤条件的大文件" : "没有找到符合条件的大文件" }}
          </div>
        </div>
      </template>
    </div>
  </div>
</template>