<script setup lang="ts">
import { Copy, FolderOpen, PartyPopper, Search, Trash2 } from "@lucide/vue";
import { computed, onMounted, onUnmounted, ref } from "vue";
import { api, onProgress, type UnlistenFn } from "../api";
import ProgressBar from "../components/ProgressBar.vue";
import type { DuplicateGroup, ProgressEvent } from "../types";
import { confirmAction } from "../utils/confirm";
import { defaultUsersDir, getOS } from "../utils/platform";
import { formatBytes, formatTime } from "../utils/format";

const rootsText = ref("C:\\Users");
const os = ref("windows");
const rootsPlaceholder = computed(() =>
  os.value === "windows"
    ? "多个位置用逗号分隔，例如 C:\\Users, D:\\Docs"
    : "多个位置用逗号分隔，例如 /home/用户名, /srv/docs",
);
const minSizeMb = ref(1);
const maxGroups = ref(100);
const groups = ref<DuplicateGroup[]>([]);
const scanning = ref(false);
const cleaning = ref(false);
const progress = ref<ProgressEvent | null>(null);
const error = ref("");
const scanned = ref(false);
// 组内文件勾选状态：groupIndex -> filePath -> checked
const sel = ref<Record<number, Record<string, boolean>>>({});
let unlisten: UnlistenFn | null = null;

onMounted(async () => {
  os.value = await getOS();
  rootsText.value = defaultUsersDir(os.value);
  unlisten = await onProgress((e) => {
    if (e.phase.startsWith("dup")) progress.value = { ...e };
  });
});
onUnmounted(() => unlisten?.());

async function doScan() {
  const roots = rootsText.value
    .split(/[,，;；\n]/)
    .map((s) => s.trim())
    .filter(Boolean);
  if (roots.length === 0) {
    error.value = "请至少输入一个扫描位置（多个位置用逗号分隔）";
    return;
  }
  scanning.value = true;
  error.value = "";
  progress.value = { phase: "dup", current: 0, total: 0, message: "准备扫描…" };
  try {
    groups.value = await api.scanDuplicates(roots, minSizeMb.value, maxGroups.value);
    // 默认保留每组最早的文件，勾选其余
    const s: Record<number, Record<string, boolean>> = {};
    groups.value.forEach((g, gi) => {
      const sorted = [...g.files].sort((a, b) => a.modified_ms - b.modified_ms);
      const m: Record<string, boolean> = {};
      sorted.forEach((f, fi) => {
        m[f.path] = fi > 0; // 第一个（最早）默认保留
      });
      s[gi] = m;
    });
    sel.value = s;
    scanned.value = true;
  } catch (e) {
    error.value = String(e);
  } finally {
    scanning.value = false;
    progress.value = null;
  }
}

const selectedFiles = computed(() => {
  const out: { path: string; size: number }[] = [];
  groups.value.forEach((g, gi) => {
    const m = sel.value[gi] ?? {};
    for (const f of g.files) {
      if (m[f.path]) out.push({ path: f.path, size: f.size });
    }
  });
  return out;
});

const selectedBytes = computed(() => selectedFiles.value.reduce((s, f) => s + f.size, 0));
const totalWasted = computed(() => groups.value.reduce((s, g) => s + g.wasted, 0));

async function doClean() {
  if (selectedFiles.value.length === 0) {
    error.value = "没有勾选任何重复文件";
    return;
  }
  const ok = await confirmAction({
    title: "删除重复文件",
    icon: Copy,
    message: `即将直接删除 ${selectedFiles.value.length} 个重复文件，释放约 ${formatBytes(selectedBytes.value)}。此操作不可恢复（不进回收站）。`,
    confirmText: "删除",
    danger: true,
  });
  if (!ok) return;
  cleaning.value = true;
  error.value = "";
  try {
    await api.cleanJunk(
      selectedFiles.value.map((f) => ({ path: f.path, category_id: "duplicate", size: f.size })),
      { to_recycle_bin: false },
    );
    // 清理后重新扫描刷新列表
    await doScan();
  } catch (e) {
    error.value = String(e);
  } finally {
    cleaning.value = false;
  }
}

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
      <div class="page-title">重复文件查找</div>
      <div class="page-desc">按 大小 → 前 64KB 哈希 → 完整哈希 三级比对，精准找出内容完全相同的文件</div>
    </div>
    <div class="page-body">
      <div class="notice notice-info">
        默认策略：每组保留<b>最早</b>的文件，勾选其余副本。删除前请自行确认，建议先用「打开位置」核对。
      </div>

      <div class="card">
        <div class="form-row">
          <div class="form-field" style="flex: 1">
            <label>扫描位置</label>
            <input v-model="rootsText" class="input input-wide" :placeholder="rootsPlaceholder" />
          </div>
        </div>
        <div class="form-row">
          <div class="form-field">
            <label>最小大小</label>
            <input v-model.number="minSizeMb" class="input input-num" type="number" min="1" />
            <label>MB</label>
          </div>
          <div class="form-field">
            <label>最多组数</label>
            <input v-model.number="maxGroups" class="input input-num" type="number" min="10" max="1000" />
          </div>
          <button class="btn btn-primary" :disabled="scanning" @click="doScan">
            <Search v-if="!scanning" :size="14" />
            <span>{{ scanning ? "扫描中…" : "扫描重复" }}</span>
          </button>
          <button
            class="btn btn-danger"
            :disabled="scanning || cleaning || selectedFiles.length === 0"
            @click="doClean"
          >
            <Trash2 v-if="!cleaning" :size="14" />
            <span>{{ cleaning ? "清理中…" : `删除选中（${formatBytes(selectedBytes)}）` }}</span>
          </button>
        </div>
        <ProgressBar :event="progress" />
        <div v-if="error" class="notice notice-warn">{{ error }}</div>
      </div>

      <template v-if="scanned">
        <div class="stat-grid">
          <div class="stat-card">
            <div class="stat-label">重复组</div>
            <div class="stat-value">{{ groups.length }} 组</div>
          </div>
          <div class="stat-card">
            <div class="stat-label">可释放空间</div>
            <div class="stat-value" style="color: var(--accent)">{{ formatBytes(totalWasted) }}</div>
            <div class="stat-sub">当前勾选 {{ selectedFiles.length }} 个文件</div>
          </div>
        </div>

        <div v-for="(g, gi) in groups" :key="g.hash + gi" class="dup-group">
          <div class="dup-head">
            <span class="badge badge-info">{{ g.files.length }} 个相同</span>
            <span class="text-dim">每个 {{ formatBytes(g.size) }}</span>
            <span class="badge badge-low">可释放 {{ formatBytes(g.wasted) }}</span>
            <span class="dup-hash mono" :title="g.hash">blake3:{{ g.hash.slice(0, 16) }}…</span>
            <span style="flex: 1"></span>
            <button class="btn btn-sm" @click="sel[gi] = Object.fromEntries(g.files.map((f) => [f.path, false]))">保留全部</button>
            <button class="btn btn-sm" @click="sel[gi] = Object.fromEntries(g.files.map((f, i) => [f.path, i > 0]))">保留最早</button>
          </div>
          <div v-for="f in [...g.files].sort((a, b) => a.modified_ms - b.modified_ms)" :key="f.path" class="dup-file-row">
            <input type="checkbox" :checked="sel[gi]?.[f.path]" @change="sel[gi][f.path] = !sel[gi][f.path]" />
            <span class="path-cell mono" style="flex: 1" :title="f.path">{{ f.path }}</span>
            <span class="text-faint" style="font-size: 12px">{{ formatTime(f.modified_ms) }}</span>
            <button class="btn btn-sm" @click="reveal(f.path)" title="打开所在位置">
              <FolderOpen :size="14" />
            </button>
          </div>
        </div>
        <div v-if="groups.length === 0" class="empty">
          <div class="empty-icon"><PartyPopper :size="40" :stroke-width="1.5" /></div>
          没有找到重复文件
        </div>
      </template>
    </div>
  </div>
</template>