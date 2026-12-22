<script setup lang="ts">
import { HardDrive, History } from "@lucide/vue";
import { onActivated, ref } from "vue";
import { api } from "../api";
import type { CleanReport, DriveInfo } from "../types";
import { formatBytes, formatDuration, formatTime, percent } from "../utils/format";

const drives = ref<DriveInfo[]>([]);
const history = ref<CleanReport[]>([]);
const loading = ref(true);

// onActivated 在 KeepAlive 下首次挂载与每次切回时都会触发，保证清理后磁盘数据是新的
onActivated(async () => {
  try {
    const [d, h] = await Promise.all([api.driveOverview(), api.listHistory()]);
    drives.value = d;
    history.value = h.slice(0, 5);
  } finally {
    loading.value = false;
  }
});

const totalFree = () => drives.value.reduce((s, d) => s + d.free, 0);
const totalSize = () => drives.value.reduce((s, d) => s + d.total, 0);
const totalFreed = () => history.value.reduce((s, r) => s + r.freed_bytes, 0);
</script>

<template>
  <div class="view">
    <div class="page-header">
      <div class="page-title">仪表盘</div>
      <div class="page-desc">磁盘空间总览与最近清理动态</div>
    </div>
    <div class="page-body">
      <div v-if="loading" class="empty">加载中…</div>
      <template v-else>
        <div class="stat-grid">
          <div class="stat-card">
            <div class="stat-label">磁盘总容量</div>
            <div class="stat-value">{{ formatBytes(totalSize()) }}</div>
            <div class="stat-sub">{{ drives.length }} 个分区</div>
          </div>
          <div class="stat-card">
            <div class="stat-label">可用空间</div>
            <div class="stat-value" style="color: var(--green)">
              {{ formatBytes(totalFree()) }}
            </div>
            <div class="stat-sub">占比 {{ percent(totalFree(), totalSize()) }}%</div>
          </div>
          <div class="stat-card">
            <div class="stat-label">最近清理记录</div>
            <div class="stat-value">{{ history.length }} 条</div>
            <div class="stat-sub">近 5 次共释放 {{ formatBytes(totalFreed()) }}</div>
          </div>
        </div>

        <div class="card">
          <div class="card-title">
            <HardDrive :size="15" />
            磁盘分区
          </div>
          <div class="stat-grid">
            <div v-for="d in drives" :key="d.mount" class="stat-card drive-card">
              <div class="drive-head">
                <span class="drive-name">
                  {{ d.name }}
                  <span v-if="d.is_system" class="badge badge-info" style="margin-left: 6px">系统</span>
                </span>
                <span class="badge badge-dim">{{ d.kind === "local" ? "本地" : d.kind }}</span>
              </div>
              <div class="drive-bar">
                <div
                  class="used"
                  :class="{ warn: percent(d.used, d.total) > 90 }"
                  :style="{ width: percent(d.used, d.total) + '%' }"
                ></div>
              </div>
              <div class="drive-meta">
                已用 {{ formatBytes(d.used) }} / {{ formatBytes(d.total) }} ·
                剩余 {{ formatBytes(d.free) }}（{{ percent(d.free, d.total) }}%）
              </div>
            </div>
          </div>
        </div>

        <div class="card">
          <div class="card-title">
            <History :size="15" />
            最近清理
          </div>
          <div v-if="history.length === 0" class="text-faint" style="padding: 8px 0">
            还没有清理记录，去「垃圾清理」开始第一次清理吧。
          </div>
          <table v-else class="data-table">
            <thead>
              <tr>
                <th>时间</th>
                <th>释放空间</th>
                <th>删除项</th>
                <th>耗时</th>
                <th>方式</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="r in history" :key="r.record_id">
                <td>{{ formatTime(r.timestamp_ms) }}</td>
                <td class="size-cell">{{ formatBytes(r.freed_bytes) }}</td>
                <td>{{ r.deleted_count }} 项</td>
                <td>{{ formatDuration(r.duration_ms) }}</td>
                <td>
                  <span class="badge" :class="r.to_recycle_bin ? 'badge-info' : 'badge-dim'">
                    {{ r.to_recycle_bin ? "回收站" : "直接删除" }}
                  </span>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </template>
    </div>
  </div>
</template>