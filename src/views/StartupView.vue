<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { api } from "../api";
import type { StartupItem } from "../types";

const items = ref<StartupItem[]>([]);
const loading = ref(false);
const error = ref("");
const keyword = ref("");
const onlyEnabled = ref(false);

async function load() {
  loading.value = true;
  error.value = "";
  try {
    items.value = await api.listStartup();
  } catch (e) {
    error.value = String(e);
  } finally {
    loading.value = false;
  }
}
onMounted(load);

const enabledCount = computed(() => items.value.filter((i) => i.enabled).length);

const filtered = computed(() => {
  const kw = keyword.value.trim().toLowerCase();
  return items.value.filter((it) => {
    if (onlyEnabled.value && !it.enabled) return false;
    if (!kw) return true;
    return (
      it.name.toLowerCase().includes(kw) ||
      it.command.toLowerCase().includes(kw) ||
      it.location.toLowerCase().includes(kw)
    );
  });
});

async function remove(item: StartupItem) {
  if (
    !confirm(
      `即将删除启动项「${item.name}」\n${item.command}\n\n删除后该软件将不再随系统启动（不会卸载软件本身）。是否继续？`,
    )
  ) {
    return;
  }
  try {
    await api.removeStartup(item.id);
    await load();
  } catch (e) {
    error.value = String(e);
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
      <div class="page-title">启动项</div>
      <div class="page-desc">管理系统启动时自动运行的程序，禁用多余项可加快开机速度</div>
    </div>
    <div class="page-body">
      <div class="notice notice-info">
        数据来源：注册表 Run 键与「启动」文件夹。删除启动项不会卸载软件本身，如需恢复请重新在软件内开启「开机自启」。
      </div>

      <div class="card">
        <div class="form-row">
          <div class="form-field" style="flex: 1">
            <label>搜索</label>
            <input v-model="keyword" class="input input-wide" placeholder="按名称 / 命令 / 位置过滤…" />
          </div>
          <div class="form-field">
            <label>仅看已启用</label>
            <div class="switch" :class="{ on: onlyEnabled }" @click="onlyEnabled = !onlyEnabled"></div>
          </div>
          <button class="btn" :disabled="loading" @click="load">
            {{ loading ? "加载中…" : "🔄 刷新" }}
          </button>
        </div>
        <div v-if="error" class="notice notice-warn">{{ error }}</div>
      </div>

      <div class="stat-grid">
        <div class="stat-card">
          <div class="stat-label">启动项总数</div>
          <div class="stat-value">{{ items.length }}</div>
        </div>
        <div class="stat-card">
          <div class="stat-label">已启用</div>
          <div class="stat-value" style="color: var(--accent)">{{ enabledCount }}</div>
          <div class="stat-sub">禁用其余项可减少开机负担</div>
        </div>
      </div>

      <div class="card" v-if="filtered.length">
        <table class="data-table table-fixed">
          <thead>
            <tr>
              <th style="width: 160px">名称</th>
              <th>命令</th>
              <th style="width: 160px">来源</th>
              <th style="width: 72px">状态</th>
              <th style="width: 96px"></th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="it in filtered" :key="it.id">
              <td style="font-weight: 600" :title="it.name">{{ it.name }}</td>
              <td class="path-cell mono" :title="it.command">{{ it.command }}</td>
              <td>
                <span class="badge" :class="it.source === 'registry' ? 'badge-info' : 'badge-dim'">
                  {{ it.source === "registry" ? "注册表" : "启动文件夹" }}
                </span>
                <div
                  class="text-faint ellipsis"
                  style="font-size: 11px; margin-top: 2px"
                  :title="it.location"
                >
                  {{ it.location }}
                </div>
              </td>
              <td>
                <span class="badge" :class="it.enabled ? 'badge-on' : 'badge-off'">
                  {{ it.enabled ? "已启用" : "已禁用" }}
                </span>
              </td>
              <td style="white-space: nowrap">
                <button
                  v-if="it.source === 'folder'"
                  class="btn btn-sm"
                  style="margin-right: 6px"
                  @click="reveal(it.location)"
                  title="打开所在文件夹"
                >
                  📂
                </button>
                <button class="btn btn-sm btn-danger" @click="remove(it)">删除</button>
              </td>
            </tr>
          </tbody>
        </table>
      </div>

      <div v-else-if="!loading" class="empty">
        <div class="empty-icon">🚀</div>
        {{ items.length === 0 ? "没有发现任何启动项" : "没有匹配的结果" }}
      </div>
    </div>
  </div>
</template>