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
import DonationDialog from "./components/DonationDialog.vue";
import ConfirmDialog from "./components/ConfirmDialog.vue";
import SplashScreen from "./components/SplashScreen.vue";
import { confirmState, settleConfirm } from "./utils/confirm";
import {
  ChartPie,
  Coffee,
  Copy,
  Gauge,
  HardDrive,
  History,
  Moon,
  Rocket,
  Sparkles,
  Sun,
  Trash2,
} from "@lucide/vue";

/* 侧边栏导航：线性 SVG 图标（Lucide），currentColor 随主题/悬停/选中态变色 */
const views = [
  { id: "dashboard", name: "仪表盘", icon: Gauge, comp: DashboardView },
  { id: "junk", name: "垃圾清理", icon: Trash2, comp: JunkView },
  { id: "large", name: "大文件", icon: HardDrive, comp: LargeFilesView },
  { id: "dup", name: "重复文件", icon: Copy, comp: DuplicatesView },
  { id: "usage", name: "磁盘分析", icon: ChartPie, comp: DiskUsageView },
  { id: "startup", name: "启动项", icon: Rocket, comp: StartupView },
  { id: "history", name: "清理历史", icon: History, comp: HistoryView },
] as const;

const current = ref<string>("dashboard");
const version = ref("");

/* 主题：默认深色，可切浅色；选择持久化到 localStorage，启动时同步应用避免闪屏 */
const THEME_KEY = "magicclean.theme";
const theme = ref<"dark" | "light">(
  localStorage.getItem(THEME_KEY) === "light" ? "light" : "dark",
);
document.documentElement.dataset.theme = theme.value;

function toggleTheme() {
  theme.value = theme.value === "dark" ? "light" : "dark";
  localStorage.setItem(THEME_KEY, theme.value);
  document.documentElement.dataset.theme = theme.value;
}

/* 赞赏码弹窗：每次启动都会弹出（不再限制 3 次、关闭不等于永久关闭）；
   只有点击「已赞助」才写入永久标记，此后不再弹出 */
const TIPPED_KEY = "magicclean.donation.tipped";
const showDonation = ref(false);

/* 启动引导页：展示期间暂不弹赞赏码，引导页结束（done）后再判断是否弹出 */
const splashDone = ref(false);
function onSplashDone() {
  splashDone.value = true;
  if (localStorage.getItem(TIPPED_KEY) !== "1") {
    showDonation.value = true;
  }
}

const activeComp = computed(
  () => views.find((v) => v.id === current.value)?.comp ?? DashboardView,
);

onMounted(async () => {
  // 清理旧版本的弹出计数/关闭标记（旧「3 次锁定」机制已废弃）
  localStorage.removeItem("magicclean.donation.shown");
  localStorage.removeItem("magicclean.donation.closed");
  // 赞赏码弹窗改由引导页退场回调 onSplashDone 触发，避免与引导页重叠
  try {
    version.value = await api.version();
  } catch {
    version.value = "?";
  }
});

/** 仅关闭本次弹窗，下次启动仍会弹出 */
function closeDonation() {
  showDonation.value = false;
}

/** 点击「已赞助」：写入永久标记，此后不再弹出 */
function tippedDonation() {
  showDonation.value = false;
  localStorage.setItem(TIPPED_KEY, "1");
}

/** 侧边栏手动打开：用户主动点击，不受「已赞助」标记限制 */
function openDonation() {
  showDonation.value = true;
}
</script>

<template>
  <div class="app-shell">
    <!-- 启动引导页：覆盖全屏，结束后才显示主界面并弹出赞赏码 -->
    <SplashScreen v-if="!splashDone" :version="version" @done="onSplashDone" />
    <aside class="sidebar">
      <div class="brand">
        <div class="brand-logo"><Sparkles :size="18" :stroke-width="2" /></div>
        <div>
          <div class="brand-name">MagicClean</div>
          <div class="brand-sub">系统垃圾清理</div>
        </div>
        <button
          class="theme-toggle"
          :title="theme === 'dark' ? '切换到浅色主题' : '切换到深色主题'"
          @click="toggleTheme"
        >
          <component :is="theme === 'dark' ? Sun : Moon" :size="16" :stroke-width="1.75" />
        </button>
      </div>
      <div
        v-for="v in views"
        :key="v.id"
        class="nav-item"
        :class="{ active: current === v.id }"
        @click="current = v.id"
      >
        <component :is="v.icon" class="nav-icon" :size="18" :stroke-width="1.75" />
        {{ v.name }}
      </div>
      <div class="sidebar-footer">
        v{{ version }} ·
        <button class="tip-entry" title="支持开发者：打开赞赏码" @click="openDonation">
          <Coffee :size="12" />
          赞助
        </button>
      </div>
    </aside>
    <main class="main">
      <!-- KeepAlive 缓存各视图：切换页面不销毁组件，后台扫描/清理继续执行，切回即见进度与结果 -->
      <KeepAlive>
        <component :is="activeComp" :key="current" />
      </KeepAlive>
    </main>
    <DonationDialog v-if="showDonation" @close="closeDonation" @tipped="tippedDonation" />
    <ConfirmDialog
      :visible="confirmState.visible"
      :title="confirmState.title"
      :message="confirmState.message"
      :detail="confirmState.detail"
      :icon="confirmState.icon"
      :confirm-text="confirmState.confirmText"
      :cancel-text="confirmState.cancelText"
      :danger="confirmState.danger"
      @confirm="settleConfirm(true)"
      @cancel="settleConfirm(false)"
    />
  </div>
</template>