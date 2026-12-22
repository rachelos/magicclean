<script setup lang="ts">
import { CircleQuestionMark, TriangleExclamationPoint } from "@lucide/vue";
import type { Component } from "vue";
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";

const props = withDefaults(
  defineProps<{
    visible: boolean;
    title?: string;
    message: string;
    /** 补充信息（命令行、路径等），以等宽字体展示 */
    detail?: string;
    /** 情景图标（Lucide 组件），缺省时危险操作显示警告三角、普通显示问号圆圈 */
    icon?: Component;
    confirmText?: string;
    cancelText?: string;
    /** 危险操作：红色警示主题 */
    danger?: boolean;
  }>(),
  {
    title: "确认操作",
    confirmText: "确认",
    cancelText: "取消",
    danger: false,
  },
);

const emit = defineEmits<{ (e: "confirm"): void; (e: "cancel"): void }>();

const confirmBtn = ref<HTMLButtonElement | null>(null);

const displayIcon = computed<Component>(
  () => props.icon ?? (props.danger ? TriangleExclamationPoint : CircleQuestionMark),
);

/** 打开时自动聚焦确认按钮：回车即可确认，ESC 取消 */
watch(
  () => props.visible,
  (v) => {
    if (v) nextTick(() => confirmBtn.value?.focus());
  },
);

function onKeydown(e: KeyboardEvent) {
  if (!props.visible) return;
  if (e.key === "Escape") emit("cancel");
}

onMounted(() => window.addEventListener("keydown", onKeydown));
onBeforeUnmount(() => window.removeEventListener("keydown", onKeydown));
</script>

<template>
  <Transition name="confirm">
    <div v-if="visible" class="confirm-mask" @click.self="emit('cancel')">
      <div class="confirm-dialog" role="alertdialog" aria-modal="true">
        <div class="confirm-icon" :class="{ danger }">
          <component :is="displayIcon" :size="26" :stroke-width="1.75" />
        </div>
        <div class="confirm-title">{{ title }}</div>
        <div class="confirm-message">{{ message }}</div>
        <div v-if="detail" class="confirm-detail mono">{{ detail }}</div>
        <div class="confirm-actions">
          <button class="btn confirm-btn" @click="emit('cancel')">{{ cancelText }}</button>
          <button
            ref="confirmBtn"
            class="btn confirm-btn"
            :class="danger ? 'btn-danger' : 'btn-primary'"
            @click="emit('confirm')"
          >
            {{ confirmText }}
          </button>
        </div>
      </div>
    </div>
  </Transition>
</template>

<style scoped>
.confirm-mask {
  position: fixed;
  inset: 0;
  z-index: 1100; /* 高于赞赏弹窗（1000） */
  background: rgba(10, 12, 16, 0.66);
  backdrop-filter: blur(3px);
  display: flex;
  align-items: center;
  justify-content: center;
}

.confirm-dialog {
  width: 400px;
  background: linear-gradient(180deg, #242936, #1f232c);
  border: 1px solid var(--border);
  border-radius: 16px;
  padding: 26px 26px 22px;
  text-align: center;
  box-shadow: 0 24px 64px rgba(0, 0, 0, 0.55);
}

.confirm-icon {
  width: 52px;
  height: 52px;
  margin: 0 auto 14px;
  border-radius: 50%;
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--accent);
  background: var(--accent-soft);
  border: 1px solid rgba(255, 159, 67, 0.35);
  box-shadow: 0 0 24px rgba(255, 159, 67, 0.16);
}

.confirm-icon.danger {
  color: var(--red);
  background: rgba(255, 107, 107, 0.12);
  border-color: rgba(255, 107, 107, 0.4);
  box-shadow: 0 0 24px rgba(255, 107, 107, 0.16);
}

.confirm-title {
  font-size: 15px;
  font-weight: 700;
  margin-bottom: 8px;
}

.confirm-message {
  font-size: 13px;
  color: var(--text-dim);
  line-height: 1.7;
  word-break: break-word;
}

.confirm-detail {
  margin-top: 12px;
  padding: 10px 12px;
  background: var(--bg-soft);
  border: 1px solid var(--border);
  border-radius: 8px;
  color: var(--text-faint);
  text-align: left;
  max-height: 110px;
  overflow-y: auto;
  word-break: break-all;
}

.confirm-actions {
  margin-top: 20px;
  display: flex;
  justify-content: center;
  gap: 12px;
}

.confirm-btn {
  min-width: 104px;
  justify-content: center;
}

/* 弹出动画：遮罩淡入 + 对话框回弹缩放 */
.confirm-enter-active {
  transition: opacity 0.2s ease;
}

.confirm-enter-active .confirm-dialog {
  transition:
    transform 0.22s cubic-bezier(0.34, 1.56, 0.64, 1),
    opacity 0.2s ease;
}

.confirm-enter-from {
  opacity: 0;
}

.confirm-enter-from .confirm-dialog {
  transform: translateY(14px) scale(0.92);
  opacity: 0;
}

.confirm-leave-active {
  transition: opacity 0.15s ease;
}

.confirm-leave-to {
  opacity: 0;
}
</style>