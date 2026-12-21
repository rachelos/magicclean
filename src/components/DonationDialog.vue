<script setup lang="ts">
import { computed } from "vue";

const props = defineProps<{
  /** 本次是第几次弹出（用于「3 次后可关闭」计数） */
  shownCount: number;
}>();

const emit = defineEmits<{ (e: "close"): void }>();

/** 弹出满 3 次后才允许关闭 */
const canClose = computed(() => props.shownCount >= 3);

function tryClose() {
  if (canClose.value) emit("close");
}
</script>

<template>
  <div class="donation-mask" @click.self="tryClose">
    <div class="donation-dialog">
      <div class="donation-title">☕ 喜欢 MagicClean？</div>
      <div class="donation-desc">
        如果它帮你省下了时间，欢迎扫码赞赏，支持开发者持续更新
      </div>
      <img class="donation-img" src="/donation.jpg" alt="赞赏码" />
      <button class="btn btn-primary donation-close" :disabled="!canClose" @click="tryClose">
        {{ canClose ? "关闭" : `关闭（弹出 ${shownCount}/3 次后可用）` }}
      </button>
    </div>
  </div>
</template>

<style scoped>
.donation-mask {
  position: fixed;
  inset: 0;
  z-index: 1000;
  background: rgba(10, 12, 16, 0.72);
  display: flex;
  align-items: center;
  justify-content: center;
}

.donation-dialog {
  background: var(--bg-card);
  border: 1px solid var(--border);
  border-radius: 14px;
  padding: 22px 26px;
  width: 340px;
  text-align: center;
  box-shadow: 0 12px 40px rgba(0, 0, 0, 0.5);
}

.donation-title {
  font-size: 16px;
  font-weight: 700;
  margin-bottom: 6px;
}

.donation-desc {
  font-size: 12px;
  color: var(--text-dim);
  line-height: 1.6;
  margin-bottom: 14px;
}

.donation-img {
  width: 240px;
  height: 240px;
  object-fit: contain;
  border-radius: 8px;
  background: #fff;
  padding: 6px;
  margin-bottom: 16px;
}

.donation-close {
  width: 100%;
  justify-content: center;
}
</style>