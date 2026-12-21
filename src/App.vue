<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { api } from "./api";
import DashboardView from "./views/DashboardView.vue";
import JunkView from "./views/JunkView.vue";
import LargeFilesView from "./views/LargeFilesView.vue";
import DuplicatesView from "./views/DuplicatesView.vue";
import DiskUsageView from "./views/DiskUsageView.vue";
import StartupView from "./views/StartupView.vue";
import HistoryView from "./views/HistoryView.vue";

const views = [
  { id: "dashboard", name: "仪表盘", icon: "📊", comp: DashboardView },
  { id: "junk", name: "垃圾清理", icon: "🧹", comp: JunkView },
  { id: "large", name: "大文件", icon: "📦", comp: LargeFilesView },
  { id: "dup", name: "重复文件", icon: "👯", comp: DuplicatesView },
  { id: "usage", name: "磁盘分析", icon: "🗺️", comp: DiskUsageView },
  { id: "startup", name: "启动项", icon: "🚀", comp: StartupView },
  { id: "history", name: "清理历史", icon: "🕘", comp: HistoryView },
] as const;

const current = ref<string>("dashboard");
const version = ref("");

const activeComp = computed(
  () => views.find((v) => v.id === current.value)?.comp ?? DashboardView,
);

onMounted(async () => {
  try {
    version.value = await api.version();
  } catch {
    version.value = "?";
  }
});
</script>

<template>
  <div class="app-shell">
    <aside class="sidebar">
      <div class="brand">
        <div class="brand-logo">🥭</div>
        <div>
          <div class="brand-name">MagicClean</div>
          <div class="brand-sub">系统垃圾清理</div>
        </div>
      </div>
      <div
        v-for="v in views"
        :key="v.id"
        class="nav-item"
        :class="{ active: current === v.id }"
        @click="current = v.id"
      >
        <span class="nav-icon">{{ v.icon }}</span>
        {{ v.name }}
      </div>
      <div class="sidebar-footer">v{{ version }} · 本机优先 · 不联网</div>
    </aside>
    <main class="main">
      <!-- KeepAlive 缓存各视图：切换页面不销毁组件，后台扫描/清理继续执行，切回即见进度与结果 -->
      <KeepAlive>
        <component :is="activeComp" :key="current" />
      </KeepAlive>
    </main>
  </div>
</template>