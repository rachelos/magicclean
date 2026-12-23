<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
import { Sparkles } from "@lucide/vue";

/**
 * 启动引导页（Splash）：
 * - 深色极光背景 + 上升粒子 + 发光 Logo + 渐变流光标题 + 加载进度条
 * - 进度走满且停留满 MIN_SHOW 后自动退场（淡出 + 放大 + 模糊），emit("done")
 * - 点击可跳过
 * 品牌色与应用主题一致（芒果橙 #ff9f43），始终使用深色底，不随主题切换
 */
const props = withDefaults(defineProps<{ version?: string }>(), { version: "" });
const emit = defineEmits<{ done: [] }>();

const MIN_SHOW = 2300; // 最短展示时长（ms）
const FILL_TIME = 1700; // 进度条走完用时（ms）
const LEAVE_ANIM = 450; // 退场动画时长（ms）

const leaving = ref(false);
const progress = ref(0);
const stageIdx = ref(0);

const stages = [
  "正在初始化引擎…",
  "正在读取磁盘信息…",
  "正在加载界面…",
  "即将就绪…",
];

/* 上升粒子：用确定性伪随机铺满画面，负延迟让开场即有粒子在飞 */
const particles = Array.from({ length: 22 }, (_, i) => ({
  left: (i * 37 + 13) % 100,
  size: 2 + ((i * 7) % 4),
  delay: -((i * 0.83) % 6),
  duration: 5 + ((i * 1.31) % 5),
}));

let raf = 0;
let showTimer = 0;
let leaveTimer = 0;

function startLeave() {
  if (leaving.value) return;
  leaving.value = true;
  leaveTimer = window.setTimeout(() => emit("done"), LEAVE_ANIM);
}

/** 点击跳过：直接跳完成态并退场 */
function skip() {
  cancelAnimationFrame(raf);
  clearTimeout(showTimer);
  progress.value = 100;
  stageIdx.value = stages.length - 1;
  startLeave();
}

onMounted(() => {
  const start = performance.now();
  const tick = (now: number) => {
    const t = Math.min(1, (now - start) / FILL_TIME);
    // ease-out 曲线：先快后慢，更像真实加载
    progress.value = Math.round((1 - Math.pow(1 - t, 3)) * 100);
    stageIdx.value = Math.min(stages.length - 1, Math.floor(t * stages.length));
    if (t < 1 && !leaving.value) raf = requestAnimationFrame(tick);
  };
  raf = requestAnimationFrame(tick);
  showTimer = window.setTimeout(startLeave, MIN_SHOW);
});

onBeforeUnmount(() => {
  cancelAnimationFrame(raf);
  clearTimeout(showTimer);
  clearTimeout(leaveTimer);
});
</script>

<template>
  <div class="splash" :class="{ leaving }" @click="skip">
    <!-- 极光光斑 -->
    <div class="aurora aurora-a"></div>
    <div class="aurora aurora-b"></div>
    <div class="aurora aurora-c"></div>
    <!-- 科技感网格（中心亮、四周渐隐） -->
    <div class="grid"></div>
    <!-- 上升粒子 -->
    <span
      v-for="(p, i) in particles"
      :key="i"
      class="particle"
      :style="{
        left: p.left + '%',
        width: p.size + 'px',
        height: p.size + 'px',
        animationDelay: p.delay + 's',
        animationDuration: p.duration + 's',
      }"
    ></span>

    <div class="center">
      <div class="logo-wrap">
        <div class="ring"></div>
        <div class="logo"><Sparkles :size="46" :stroke-width="1.7" /></div>
      </div>
      <h1 class="title">MagicClean</h1>
      <p class="tagline">系统垃圾清理 · 让磁盘焕然一新</p>

      <div class="progress-area">
        <div class="track">
          <div class="fill" :style="{ width: progress + '%' }"></div>
        </div>
        <div class="stage-row">
          <span>{{ stages[stageIdx] }}</span>
          <span class="pct">{{ progress }}%</span>
        </div>
      </div>
    </div>

    <div class="footer">v{{ props.version || "…" }}</div>
  </div>
</template>

<style scoped>
.splash {
  position: fixed;
  inset: 0;
  z-index: 2000; /* 高于赞赏弹窗(1000)与确认框(1100) */
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
  cursor: pointer;
  background: radial-gradient(120% 120% at 50% 0%, #1d2130 0%, #14161a 55%, #0c0e12 100%);
  transition:
    opacity 0.45s ease,
    transform 0.45s ease,
    filter 0.45s ease;
}

/* 退场：淡出 + 轻微放大 + 模糊 */
.splash.leaving {
  opacity: 0;
  transform: scale(1.06);
  filter: blur(6px);
  pointer-events: none;
}

/* ===== 背景装饰 ===== */
.aurora {
  position: absolute;
  width: 58vmax;
  height: 58vmax;
  border-radius: 50%;
  filter: blur(90px);
  opacity: 0.55;
  pointer-events: none;
}

.aurora-a {
  top: -22vmax;
  left: -16vmax;
  background: radial-gradient(circle, rgba(255, 127, 42, 0.5), transparent 62%);
  animation: drift-a 13s ease-in-out infinite alternate;
}

.aurora-b {
  bottom: -26vmax;
  right: -16vmax;
  background: radial-gradient(circle, rgba(84, 160, 255, 0.26), transparent 62%);
  animation: drift-b 17s ease-in-out infinite alternate;
}

.aurora-c {
  top: 30%;
  left: 55%;
  width: 36vmax;
  height: 36vmax;
  background: radial-gradient(circle, rgba(165, 94, 234, 0.2), transparent 62%);
  animation: drift-c 21s ease-in-out infinite alternate;
}

@keyframes drift-a {
  to {
    transform: translate(9vmax, 6vmax) scale(1.15);
  }
}

@keyframes drift-b {
  to {
    transform: translate(-8vmax, -5vmax) scale(1.1);
  }
}

@keyframes drift-c {
  to {
    transform: translate(-6vmax, 4vmax) scale(0.9);
  }
}

.grid {
  position: absolute;
  inset: 0;
  background-image:
    linear-gradient(rgba(255, 255, 255, 0.035) 1px, transparent 1px),
    linear-gradient(90deg, rgba(255, 255, 255, 0.035) 1px, transparent 1px);
  background-size: 44px 44px;
  mask-image: radial-gradient(ellipse at center, black 25%, transparent 72%);
  pointer-events: none;
}

.particle {
  position: absolute;
  bottom: -12px;
  border-radius: 50%;
  background: radial-gradient(circle, rgba(255, 195, 120, 0.95), rgba(255, 159, 67, 0.12));
  box-shadow: 0 0 8px rgba(255, 159, 67, 0.55);
  animation-name: rise;
  animation-timing-function: linear;
  animation-iteration-count: infinite;
  opacity: 0;
  pointer-events: none;
}

@keyframes rise {
  0% {
    transform: translateY(0) scale(1);
    opacity: 0;
  }
  12% {
    opacity: 0.9;
  }
  85% {
    opacity: 0.4;
  }
  100% {
    transform: translateY(-108vh) scale(0.35);
    opacity: 0;
  }
}

/* ===== 中央内容 ===== */
.center {
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: center;
  z-index: 1;
}

.logo-wrap {
  position: relative;
  margin-bottom: 26px;
  animation: pop 0.7s cubic-bezier(0.2, 1.4, 0.4, 1) both;
}

@keyframes pop {
  from {
    transform: scale(0.4);
    opacity: 0;
  }
  to {
    transform: scale(1);
    opacity: 1;
  }
}

/* 环绕 Logo 的旋转光弧 */
.ring {
  position: absolute;
  inset: -13px;
  border-radius: 32px;
  background: conic-gradient(
    from 0deg,
    transparent 0deg 300deg,
    rgba(255, 159, 67, 0.9) 330deg,
    rgba(255, 216, 168, 1) 345deg,
    transparent 360deg
  );
  filter: blur(7px);
  animation: spin 2.6s linear infinite;
  pointer-events: none;
}

@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

.logo {
  position: relative;
  width: 92px;
  height: 92px;
  border-radius: 24px;
  background: linear-gradient(135deg, #ffc078, #ff9f43 45%, #ff6b35);
  color: #fff;
  display: flex;
  align-items: center;
  justify-content: center;
  animation: glow 2.2s ease-in-out infinite;
}

@keyframes glow {
  0%,
  100% {
    box-shadow:
      0 8px 34px rgba(255, 127, 42, 0.45),
      0 0 0 1px rgba(255, 255, 255, 0.12) inset;
  }
  50% {
    box-shadow:
      0 8px 60px rgba(255, 127, 42, 0.75),
      0 0 0 1px rgba(255, 255, 255, 0.2) inset;
  }
}

.title {
  font-size: 42px;
  font-weight: 800;
  letter-spacing: 1.5px;
  line-height: 1.15;
  background: linear-gradient(
    90deg,
    #cdd3e0 0%,
    #ff9f43 28%,
    #ffd8a8 50%,
    #ff9f43 72%,
    #cdd3e0 100%
  );
  background-size: 200% 100%;
  -webkit-background-clip: text;
  background-clip: text;
  color: transparent;
  animation:
    fade-up 0.6s 0.3s ease both,
    shimmer 2.4s linear infinite;
}

@keyframes shimmer {
  to {
    background-position: -200% 0;
  }
}

.tagline {
  margin-top: 8px;
  font-size: 14px;
  letter-spacing: 3px;
  color: #9aa1b0;
  animation: fade-up 0.6s 0.5s ease both;
}

@keyframes fade-up {
  from {
    opacity: 0;
    transform: translateY(14px);
  }
  to {
    opacity: 1;
    transform: none;
  }
}

/* ===== 进度条 ===== */
.progress-area {
  margin-top: 40px;
  width: 280px;
  animation: fade-up 0.6s 0.7s ease both;
}

.track {
  height: 5px;
  border-radius: 3px;
  background: rgba(255, 255, 255, 0.09);
  overflow: hidden;
}

.fill {
  height: 100%;
  border-radius: 3px;
  background: linear-gradient(90deg, #ff9f43, #ff6b35);
  box-shadow: 0 0 12px rgba(255, 159, 67, 0.8);
  transition: width 0.12s linear;
}

.stage-row {
  margin-top: 10px;
  display: flex;
  justify-content: space-between;
  font-size: 12px;
  color: #9aa1b0;
}

.pct {
  color: #ff9f43;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}

.footer {
  position: absolute;
  bottom: 18px;
  left: 0;
  right: 0;
  text-align: center;
  font-size: 11px;
  color: #565d6b;
  animation: fade-up 0.6s 0.9s ease both;
}
</style>