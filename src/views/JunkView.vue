<script setup lang="ts">
import {
  CircleCheck,
  File,
  Folder,
  FolderOpen,
  PartyPopper,
  Search,
  Trash2,
} from "@lucide/vue";
import { computed, onMounted, onUnmounted, ref } from "vue";
import { api, onProgress, type UnlistenFn } from "../api";
import ProgressBar from "../components/ProgressBar.vue";
import type {
  CategoryStat,
  CleanReport,
  CleanTarget,
  JunkCategory,
  JunkScanResult,
  ProgressEvent,
} from "../types";
import { confirmAction } from "../utils/confirm";
import { getOS, trashLabel } from "../utils/platform";
import { formatBytes, formatDuration, formatTime } from "../utils/format";

const categories = ref<JunkCategory[]>([]);
const checked = ref<Record<string, boolean>>({});
const toRecycle = ref(true);
const os = ref("windows");
const trashName = computed(() => trashLabel(os.value));
const scanning = ref(false);
const cleaning = ref(false);
const progress = ref<ProgressEvent | null>(null);
const result = ref<JunkScanResult | null>(null);
const report = ref<CleanReport | null>(null);
const expanded = ref<Record<string, boolean>>({});
const entrySel = ref<Record<string, Record<string, boolean>>>({});
const error = ref("");
let unlisten: UnlistenFn | null = null;

onMounted(async () => {
  const [osName, cats] = await Promise.all([getOS(), api.junkCategories()]);
  os.value = osName;
  categories.value = cats;
  for (const c of categories.value) checked.value[c.id] = c.default_enabled;
  unlisten = await onProgress(handleProgress);
});
onUnmounted(() => unlisten?.());

function handleProgress(e: ProgressEvent) {
  if (e.phase === "scan" || e.phase === "clean") progress.value = { ...e };
}

const selectedIds = computed(() =>
  categories.value.filter((c) => checked.value[c.id]).map((c) => c.id),
);

async function doScan() {
  if (selectedIds.value.length === 0) {
    error.value = "请至少勾选一个垃圾类别";
    return;
  }
  scanning.value = true;
  error.value = "";
  report.value = null;
  progress.value = {
    phase: "scan",
    current: 0,
    total: selectedIds.value.length,
    message: "准备扫描…",
  };
  try {
    const r = await api.scanJunk(selectedIds.value);
    result.value = r;
    for (const cat of r.categories) {
      expanded.value[cat.id] = cat.size > 0;
      const m: Record<string, boolean> = {};
      for (const e of cat.shown_entries) m[e.path] = true;
      entrySel.value[cat.id] = m;
    }
  } catch (e) {
    error.value = String(e);
  } finally {
    scanning.value = false;
    progress.value = null;
  }
}

function catSelectedSize(cat: CategoryStat): number {
  const m = entrySel.value[cat.id] ?? {};
  return cat.shown_entries.reduce((s, e) => s + (m[e.path] ? e.size : 0), 0);
}

function catSelectedCount(cat: CategoryStat): number {
  const m = entrySel.value[cat.id] ?? {};
  return cat.shown_entries.filter((e) => m[e.path]).length;
}

const totalSelectedSize = computed(() =>
  (result.value?.categories ?? []).reduce((s, c) => s + catSelectedSize(c), 0),
);
const totalSelectedCount = computed(() =>
  (result.value?.categories ?? []).reduce((s, c) => s + catSelectedCount(c), 0),
);

function toggleAllInCat(cat: CategoryStat, val: boolean) {
  const m = entrySel.value[cat.id];
  if (!m) return;
  for (const e of cat.shown_entries) m[e.path] = val;
}

async function doClean() {
  const targets: CleanTarget[] = [];
  for (const cat of result.value?.categories ?? []) {
    const m = entrySel.value[cat.id] ?? {};
    for (const e of cat.shown_entries) {
      if (m[e.path]) targets.push({ path: e.path, category_id: cat.id, size: e.size });
    }
  }
  if (targets.length === 0) {
    error.value = "没有勾选任何清理项";
    return;
  }
  const ok = await confirmAction({
    title: "清理确认",
    icon: Trash2,
    message: toRecycle.value
      ? `即将把 ${targets.length} 个条目移入${trashName.value}（可恢复），共计约 ${formatBytes(totalSelectedSize.value)}。`
      : `即将直接删除 ${targets.length} 个条目（不可恢复），共计约 ${formatBytes(totalSelectedSize.value)}。`,
    confirmText: toRecycle.value ? `移入${trashName.value}` : "直接删除",
    danger: !toRecycle.value,
  });
  if (!ok) return;
  cleaning.value = true;
  error.value = "";
  progress.value = { phase: "clean", current: 0, total: targets.length, message: "准备清理…" };
  try {
    report.value = await api.cleanJunk(targets, { to_recycle_bin: toRecycle.value });
    result.value = null;
  } catch (e) {
    error.value = String(e);
  } finally {
    cleaning.value = false;
    progress.value = null;
  }
}

async function reveal(path: string) {
  try {
    await api.reveal(path);
  } catch {
    /* 路径可能不存在 */
  }
}
</script>

<template>
  <div class="view">
    <div class="page-header">
      <div class="page-title">垃圾清理</div>
      <div class="page-desc">扫描系统各角落的垃圾文件，安全释放磁盘空间</div>
    </div>
    <div class="page-body">
      <div class="notice notice-info">
        扫描只读不写，清理前会列出全部内容供你勾选。「{{ trashName }}」模式可将文件移入{{ trashName }}以便恢复。
      </div>

      <div class="card">
        <div class="card-title">选择要扫描的类别</div>
        <div class="stat-grid">
          <label v-for="c in categories" :key="c.id" class="stat-card checkbox-row" style="align-items: flex-start">
            <input v-model="checked[c.id]" type="checkbox" style="margin-top: 2px" />
            <div>
              <div style="font-weight: 600">
                {{ c.name }}
                <span class="badge" :class="c.risk === 'safe' ? 'badge-safe' : 'badge-low'" style="margin-left: 6px">
                  {{ c.risk === "safe" ? "安全" : "低风险" }}
                </span>
              </div>
              <div class="text-faint" style="font-size: 11px; margin-top: 4px; line-height: 1.5">
                {{ c.description }}
              </div>
            </div>
          </label>
        </div>

        <div class="form-row" style="margin-top: 6px">
          <div class="form-field">
            <label>清理方式</label>
            <div class="switch" :class="{ on: toRecycle }" @click="toRecycle = !toRecycle"></div>
            <span class="text-dim" style="font-size: 12px">
              {{ toRecycle ? `移入${trashName}（可恢复）` : "直接删除（不可恢复）" }}
            </span>
          </div>
          <button class="btn btn-primary" :disabled="scanning || cleaning" @click="doScan">
            <Search v-if="!scanning" :size="14" />
            <span>{{ scanning ? "扫描中…" : "开始扫描" }}</span>
          </button>
        </div>
        <ProgressBar :event="progress" />
        <div v-if="error" class="notice notice-warn">{{ error }}</div>
      </div>

      <!-- 扫描结果 -->
      <template v-if="result">
        <div class="stat-grid">
          <div class="stat-card">
            <div class="stat-label">可清理垃圾</div>
            <div class="stat-value" style="color: var(--accent)">{{ formatBytes(result.total_size) }}</div>
            <div class="stat-sub">{{ result.total_files }} 个文件 · 耗时 {{ formatDuration(result.duration_ms) }}</div>
          </div>
          <div class="stat-card">
            <div class="stat-label">当前勾选</div>
            <div class="stat-value">{{ formatBytes(totalSelectedSize) }}</div>
            <div class="stat-sub">{{ totalSelectedCount }} 项</div>
          </div>
        </div>

        <div v-for="cat in result.categories" :key="cat.id" class="cat-panel">
          <div class="cat-head" @click="expanded[cat.id] = !expanded[cat.id]">
            <span class="tree-toggle">{{ expanded[cat.id] ? "▼" : "▶" }}</span>
            <div style="flex: 1">
              <div class="cat-name">
                {{ cat.name }}
                <span class="badge" :class="cat.risk === 'safe' ? 'badge-safe' : 'badge-low'" style="margin-left: 6px">
                  {{ cat.risk === "safe" ? "安全" : "低风险" }}
                </span>
              </div>
              <div class="cat-count">
                {{ cat.file_count }} 个文件
                <span v-if="cat.hidden_count > 0"> · 另有 {{ cat.hidden_count }} 项未展示（按大小取前 300）</span>
              </div>
            </div>
            <span class="cat-size">{{ formatBytes(cat.size) }}</span>
            <button class="btn btn-sm" @click.stop="toggleAllInCat(cat, true)">全选</button>
            <button class="btn btn-sm" @click.stop="toggleAllInCat(cat, false)">全不选</button>
          </div>
          <div v-if="expanded[cat.id] && cat.shown_entries.length" class="cat-body">
            <table class="data-table">
              <thead>
                <tr>
                  <th style="width: 32px"></th>
                  <th>路径</th>
                  <th style="width: 90px">大小</th>
                  <th style="width: 150px">修改时间</th>
                  <th style="width: 70px"></th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="e in cat.shown_entries" :key="e.path">
                  <td>
                    <input
                      type="checkbox"
                      :checked="entrySel[cat.id]?.[e.path]"
                      @change="entrySel[cat.id][e.path] = !entrySel[cat.id][e.path]"
                    />
                  </td>
                  <td class="path-cell mono" :title="e.path">
                    <component
                      :is="e.is_dir ? Folder : File"
                      class="path-ico"
                      :class="e.is_dir ? 'ico-dir' : 'ico-file'"
                      :size="13"
                    />
                    {{ e.path }}
                  </td>
                  <td class="size-cell">{{ formatBytes(e.size) }}</td>
                  <td class="text-dim" style="font-size: 12px">{{ formatTime(e.modified_ms) }}</td>
                  <td>
                    <button class="btn btn-sm" @click="reveal(e.path)" title="打开所在位置">
                      <FolderOpen :size="14" />
                    </button>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
          <div v-else-if="expanded[cat.id]" class="cat-body" style="padding: 14px" >
            <span class="text-faint ico-inline"><PartyPopper :size="13" /> 该类别没有可清理的内容</span>
          </div>
        </div>

        <div class="form-row">
          <button class="btn btn-primary" :disabled="cleaning || totalSelectedCount === 0" @click="doClean">
            <Trash2 v-if="!cleaning" :size="14" />
            <span>{{ cleaning ? "清理中…" : `立即清理（${formatBytes(totalSelectedSize)}）` }}</span>
          </button>
        </div>
        <ProgressBar :event="progress" />
      </template>

      <!-- 清理完成报告 -->
      <div v-if="report" class="card">
        <div class="card-title">
          <CircleCheck :size="15" style="color: var(--green)" />
          清理完成
        </div>
        <div class="notice notice-ok">
          释放 <b>{{ formatBytes(report.freed_bytes) }}</b> · 删除 {{ report.deleted_count }} 项
          <span v-if="report.failed_count > 0"> · 失败 {{ report.failed_count }} 项（可能被占用或权限不足）</span>
          · 耗时 {{ formatDuration(report.duration_ms) }} · {{ report.note }}
        </div>
        <table class="data-table">
          <thead>
            <tr>
              <th>类别</th>
              <th style="width: 110px">释放</th>
              <th style="width: 80px">数量</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="c in report.categories" :key="c.category_id">
              <td>{{ c.name }}</td>
              <td class="size-cell">{{ formatBytes(c.size) }}</td>
              <td>{{ c.count }}</td>
            </tr>
          </tbody>
        </table>
      </div>
    </div>
  </div>
</template>