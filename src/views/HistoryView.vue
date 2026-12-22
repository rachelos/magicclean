<script setup lang="ts">
import { ClipboardList, History, Inbox, Scale, Trash2 } from "@lucide/vue";
import { computed, onActivated, ref } from "vue";
import { api } from "../api";
import type { CleanReport, HistoryDiff } from "../types";
import { confirmAction } from "../utils/confirm";
import { formatBytes, formatDuration, formatTime } from "../utils/format";

const records = ref<CleanReport[]>([]);
const loading = ref(false);
const error = ref("");
const expanded = ref<Record<string, boolean>>({});
const compareSel = ref<string[]>([]);
const diff = ref<HistoryDiff | null>(null);
const comparing = ref(false);

async function load() {
  loading.value = true;
  error.value = "";
  try {
    records.value = await api.listHistory();
  } catch (e) {
    error.value = String(e);
  } finally {
    loading.value = false;
  }
}
// 每次切回本页自动刷新（含首次挂载），清理完成后立即能看到新记录
onActivated(load);

const totalFreed = computed(() => records.value.reduce((s, r) => s + r.freed_bytes, 0));
const totalDeleted = computed(() => records.value.reduce((s, r) => s + r.deleted_count, 0));

function toggleCompare(id: string) {
  const i = compareSel.value.indexOf(id);
  if (i >= 0) {
    compareSel.value.splice(i, 1);
  } else {
    compareSel.value.push(id);
    if (compareSel.value.length > 2) compareSel.value.shift();
  }
  diff.value = null;
}

function compareLabel(id: string): string {
  const i = compareSel.value.indexOf(id);
  return i === 0 ? "A" : i === 1 ? "B" : "";
}

async function doCompare() {
  if (compareSel.value.length !== 2) {
    error.value = "请勾选两条记录进行对比";
    return;
  }
  comparing.value = true;
  error.value = "";
  try {
    diff.value = await api.compareHistory(compareSel.value[0], compareSel.value[1]);
  } catch (e) {
    error.value = String(e);
  } finally {
    comparing.value = false;
  }
}

async function removeRecord(r: CleanReport) {
  const ok = await confirmAction({
    title: "删除记录",
    icon: History,
    message: `即将删除 ${formatTime(r.timestamp_ms)} 的清理记录。`,
    confirmText: "删除",
  });
  if (!ok) return;
  try {
    await api.deleteHistory(r.record_id);
    compareSel.value = compareSel.value.filter((id) => id !== r.record_id);
    diff.value = null;
    await load();
  } catch (e) {
    error.value = String(e);
  }
}

async function clearAll() {
  const ok = await confirmAction({
    title: "清空全部历史",
    icon: History,
    message: "确定清空全部清理历史？此操作不可恢复。",
    confirmText: "全部清空",
    danger: true,
  });
  if (!ok) return;
  try {
    await api.clearHistory();
    compareSel.value = [];
    diff.value = null;
    await load();
  } catch (e) {
    error.value = String(e);
  }
}
</script>

<template>
  <div class="view">
    <div class="page-header">
      <div class="page-title">清理历史</div>
      <div class="page-desc">历次清理的记录与效果对比，追踪磁盘空间的释放趋势</div>
    </div>
    <div class="page-body">
      <div class="stat-grid">
        <div class="stat-card">
          <div class="stat-label">清理次数</div>
          <div class="stat-value">{{ records.length }}</div>
        </div>
        <div class="stat-card">
          <div class="stat-label">累计释放</div>
          <div class="stat-value" style="color: var(--accent)">{{ formatBytes(totalFreed) }}</div>
          <div class="stat-sub">共删除 {{ totalDeleted }} 项</div>
        </div>
      </div>

      <div class="card">
        <div class="flex-between mb-10">
          <div class="card-title" style="margin: 0">
            <ClipboardList :size="15" />
            记录列表
          </div>
          <div style="display: flex; gap: 8px; align-items: center">
            <span class="text-faint" style="font-size: 12px">
              {{ compareSel.length === 2 ? "已选 A / B 两条，可开始对比" : "勾选两条记录可对比差异" }}
            </span>
            <button class="btn btn-primary btn-sm" :disabled="comparing || compareSel.length !== 2" @click="doCompare">
              <Scale v-if="!comparing" :size="14" />
              <span>{{ comparing ? "对比中…" : "对比" }}</span>
            </button>
            <button class="btn btn-danger btn-sm" :disabled="records.length === 0" @click="clearAll">
              <Trash2 :size="14" />
              清空
            </button>
          </div>
        </div>
        <div v-if="error" class="notice notice-warn">{{ error }}</div>
      </div>

      <!-- 对比结果 -->
      <div v-if="diff" class="card">
        <div class="card-title">
          <Scale :size="15" />
          对比：{{ formatTime(diff.a.timestamp_ms) }} → {{ formatTime(diff.b.timestamp_ms) }}
        </div>
        <div class="notice notice-info">
          释放量变化：<b :style="{ color: diff.freed_delta >= 0 ? 'var(--accent)' : '#e5534b' }">
            {{ diff.freed_delta >= 0 ? "+" : "" }}{{ formatBytes(diff.freed_delta) }}
          </b>
          （A {{ formatBytes(diff.a.freed_bytes) }} · B {{ formatBytes(diff.b.freed_bytes) }}）
        </div>
        <table class="data-table" v-if="diff.category_deltas.length">
          <thead>
            <tr>
              <th>类别</th>
              <th style="width: 110px">A 释放</th>
              <th style="width: 110px">B 释放</th>
              <th style="width: 110px">变化</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="c in diff.category_deltas" :key="c.category_id">
              <td>{{ c.name }}</td>
              <td class="size-cell">{{ formatBytes(c.a_size) }}</td>
              <td class="size-cell">{{ formatBytes(c.b_size) }}</td>
              <td class="size-cell" :style="{ color: c.delta >= 0 ? 'var(--accent)' : '#e5534b' }">
                {{ c.delta >= 0 ? "+" : "" }}{{ formatBytes(c.delta) }}
              </td>
            </tr>
          </tbody>
        </table>
        <table class="data-table" style="margin-top: 10px" v-if="diff.drive_deltas.length">
          <thead>
            <tr>
              <th>磁盘</th>
              <th style="width: 110px">A 剩余</th>
              <th style="width: 110px">B 剩余</th>
              <th style="width: 110px">变化</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="d in diff.drive_deltas" :key="d.mount">
              <td class="mono">{{ d.mount }}</td>
              <td class="size-cell">{{ formatBytes(d.a_free) }}</td>
              <td class="size-cell">{{ formatBytes(d.b_free) }}</td>
              <td class="size-cell" :style="{ color: d.delta >= 0 ? 'var(--accent)' : '#e5534b' }">
                {{ d.delta >= 0 ? "+" : "" }}{{ formatBytes(d.delta) }}
              </td>
            </tr>
          </tbody>
        </table>
      </div>

      <!-- 记录列表 -->
      <div v-if="records.length" class="card" style="padding: 0">
        <div v-for="r in records" :key="r.record_id" class="cat-panel" style="border: none; border-bottom: 1px solid var(--border, #2a2a2a)">
          <div class="cat-head" @click="expanded[r.record_id] = !expanded[r.record_id]">
            <input
              type="checkbox"
              :checked="compareSel.includes(r.record_id)"
              @click.stop
              @change="toggleCompare(r.record_id)"
              style="margin-right: 10px"
            />
            <span v-if="compareLabel(r.record_id)" class="badge badge-info" style="margin-right: 8px">
              {{ compareLabel(r.record_id) }}
            </span>
            <span class="tree-toggle">{{ expanded[r.record_id] ? "▼" : "▶" }}</span>
            <div style="flex: 1">
              <div class="cat-name">{{ formatTime(r.timestamp_ms) }}</div>
              <div class="cat-count">
                删除 {{ r.deleted_count }} 项
                <span v-if="r.failed_count > 0"> · 失败 {{ r.failed_count }} 项</span>
                · {{ r.to_recycle_bin ? "回收站" : "直接删除" }} · 耗时 {{ formatDuration(r.duration_ms) }}
              </div>
            </div>
            <span class="cat-size" style="color: var(--accent)">{{ formatBytes(r.freed_bytes) }}</span>
            <button class="btn btn-sm btn-danger" @click.stop="removeRecord(r)">删除</button>
          </div>
          <div v-if="expanded[r.record_id]" class="cat-body">
            <table class="data-table">
              <thead>
                <tr>
                  <th>类别</th>
                  <th style="width: 110px">释放</th>
                  <th style="width: 80px">数量</th>
                  <th style="width: 80px">失败</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="c in r.categories" :key="c.category_id">
                  <td>{{ c.name }}</td>
                  <td class="size-cell">{{ formatBytes(c.size) }}</td>
                  <td>{{ c.count }}</td>
                  <td :style="c.failed > 0 ? 'color: #e5534b' : ''">{{ c.failed }}</td>
                </tr>
              </tbody>
            </table>
            <div v-if="r.drives.length" style="margin-top: 10px">
              <div class="text-faint" style="font-size: 12px; margin-bottom: 6px">清理后磁盘快照</div>
              <div style="display: flex; gap: 14px; flex-wrap: wrap">
                <span v-for="d in r.drives" :key="d.mount" class="text-dim mono" style="font-size: 12px">
                  {{ d.mount }} 剩余 {{ formatBytes(d.free) }} / {{ formatBytes(d.total) }}
                </span>
              </div>
            </div>
            <div v-if="r.note" class="text-faint" style="font-size: 12px; margin-top: 8px">备注：{{ r.note }}</div>
          </div>
        </div>
      </div>

      <div v-else-if="!loading" class="empty">
        <div class="empty-icon"><Inbox :size="40" :stroke-width="1.5" /></div>
        暂无清理记录，完成一次清理后会出现在这里
      </div>
    </div>
  </div>
</template>