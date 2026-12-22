import type { Component } from "vue";
import { reactive } from "vue";

export interface ConfirmOptions {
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
}

interface ConfirmState extends ConfirmOptions {
  visible: boolean;
  resolve?: (ok: boolean) => void;
}

/** 全局确认弹窗状态（由 App.vue 中的 ConfirmDialog 消费） */
export const confirmState = reactive<ConfirmState>({
  visible: false,
  message: "",
});

/**
 * 以 Promise 方式弹出确认框，返回用户是否确认。
 * 用法：if (!(await confirmAction({ ... }))) return;
 */
export function confirmAction(options: ConfirmOptions): Promise<boolean> {
  return new Promise<boolean>((resolve) => {
    // 上一个弹窗若尚未处理，视为取消
    confirmState.resolve?.(false);
    Object.assign(confirmState, options, { visible: true, resolve });
  });
}

/** 关闭弹窗并回传结果（由 ConfirmDialog 的 confirm/cancel 事件触发） */
export function settleConfirm(ok: boolean) {
  confirmState.visible = false;
  confirmState.resolve?.(ok);
  confirmState.resolve = undefined;
}